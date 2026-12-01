//! gg's updater: Tauri's updater plugin behind gg-core's [`UpdateBackend`]. gg-core decides
//! when to check and what the user is told; this asks the one update source the app's config
//! names (`plugins.updater` in tauri.conf.json: GitHub's latest release's `latest.json`, over
//! HTTPS), downloads the offered version, has the plugin verify its signature against the
//! public key in that config, and on Restart puts it in place and restarts.
//!
//! Nothing here can point the updater elsewhere: the endpoint and key are the config's,
//! compiled into the app. (Performance builds can be given a local test source; see
//! `update_hook.rs`, compiled only with the `perf` feature.)
//!
//! Counting (the setting on, the default): beside each check, gg-core has [`TauriUpdates`]
//! send one small request to the counting source, [`crate::COUNT_ENDPOINT`] on
//! gg.shakirul.com: `/<system>/<processor>/<version>?d=…&m=…`, a plain GET with no user agent,
//! cookie or other header of gg's. It is never a source of updates: it runs on a task of its
//! own, its answer is not read (only whether it was a 2xx, so that the day counts as
//! counted), redirects are not followed, and it gives up after [`COUNT_TIMEOUT`]. The check
//! goes on as if it were not there.

use std::sync::Mutex;
use std::time::Duration;

use gg_core::update::{
    BoxFuture, Count, FailureKind, Install, Offer, Progress, UpdateBackend, UpdateFailure, is_newer,
};
#[cfg(target_os = "linux")]
use tauri::Manager;
use tauri::{AppHandle, Runtime, Url};
use tauri_plugin_updater::{Error, Update, UpdaterExt};

/// How long the check may take.
const CHECK_TIMEOUT: Duration = Duration::from_secs(30);
/// How long the counting request may take; then it is given up, silently.
const COUNT_TIMEOUT: Duration = Duration::from_secs(10);
/// How long the download may take, all of it: the largest update (the Linux AppImage, about
/// 80 MB) on a link of about 100 kbit/s. A download that stalls is stopped much sooner
/// ([`STALL_TIMEOUT`]).
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(2 * 3600);
/// How long a connection may take to open, and a download go without receiving anything.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
const STALL_TIMEOUT: Duration = Duration::from_secs(60);

pub struct TauriUpdates {
    app: AppHandle,
    /// The counting source ([`crate::COUNT_ENDPOINT`]; a local one in a perf build, or none).
    count_endpoint: Option<Url>,
    /// The last check's offer.
    offered: Mutex<Option<Update>>,
    /// The downloaded, verified version: its update and bytes.
    downloaded: Mutex<Option<(Update, Vec<u8>)>>,
}

impl TauriUpdates {
    pub fn new(app: AppHandle, count_endpoint: Option<Url>) -> Self {
        Self {
            app,
            count_endpoint,
            offered: Mutex::new(None),
            downloaded: Mutex::new(None),
        }
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl UpdateBackend for TauriUpdates {
    fn current_version(&self) -> String {
        self.app.package_info().version.to_string()
    }

    fn blocker(&self) -> Option<gg_core::update::Blocker> {
        gg_core::update::blocker(&install(&self.app))
    }

    fn check(&self) -> BoxFuture<'_, Result<Option<Offer>, UpdateFailure>> {
        Box::pin(async move {
            let update = check_github(&self.app).await.map_err(failure)?;
            let offer = update.as_ref().map(|u| Offer {
                version: u.version.clone(),
            });
            *lock(&self.offered) = update;
            Ok(offer)
        })
    }

    fn count(&self, count: Count) -> BoxFuture<'_, bool> {
        Box::pin(async move {
            let Some(endpoint) = &self.count_endpoint else {
                return false;
            };
            send_count(
                count_url(endpoint, &self.current_version(), count),
                COUNT_TIMEOUT,
            )
            .await
        })
    }

    fn download<'a>(
        &'a self,
        version: &'a str,
        mut progress: Progress<'a>,
    ) -> BoxFuture<'a, Result<(), UpdateFailure>> {
        Box::pin(async move {
            let Some(mut update) = lock(&self.offered).clone().filter(|u| u.version == version)
            else {
                return Err(UpdateFailure::new(
                    FailureKind::Other,
                    format!("{version} was not offered"),
                ));
            };
            update.timeout = Some(DOWNLOAD_TIMEOUT);
            let mut received = 0u64;
            // Verifies the signature (and the version it was signed for) before it returns.
            let bytes = update
                .download(
                    |chunk, total| {
                        received += chunk as u64;
                        progress(received, total);
                    },
                    || {},
                )
                .await
                .map_err(failure)?;
            *lock(&self.downloaded) = Some((update, bytes));
            Ok(())
        })
    }

    fn install_and_restart(&self, version: &str) -> Result<(), UpdateFailure> {
        // Only the version asked for, as downloaded and verified.
        let Some((update, bytes)) = lock(&self.downloaded)
            .take()
            .filter(|(update, _)| update.version == version)
        else {
            return Err(UpdateFailure::new(
                FailureKind::Other,
                format!("{version} was not downloaded"),
            ));
        };
        // Verifies the bytes again, then puts them in place (on Windows the installer takes
        // over: the app exits here and the installer starts it again).
        update.install(&bytes).map_err(failure)?;
        self.app.request_restart();
        Ok(())
    }
}

/// Asks the config's update source (GitHub) for an update: the one place updates are
/// learnt from.
async fn check_github<R: Runtime>(app: &AppHandle<R>) -> Result<Option<Update>, Error> {
    app.updater_builder()
        // Strictly newer only, by gg-core's rule (never a downgrade or a pre-release).
        .version_comparator(|current, release| {
            is_newer(&current.to_string(), &release.version.to_string())
        })
        .timeout(CHECK_TIMEOUT)
        // For the check and the download: a connection that does not open, or a download
        // that stops receiving, fails rather than waits.
        .configure_client(|client| {
            client
                .connect_timeout(CONNECT_TIMEOUT)
                .read_timeout(STALL_TIMEOUT)
        })
        .build()?
        .check()
        .await
}

/// The updater's names for this system and processor, as the counting source takes them.
fn system() -> &'static str {
    if cfg!(target_os = "macos") {
        "darwin"
    } else if cfg!(windows) {
        "windows"
    } else {
        "linux"
    }
}

fn processor() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "aarch64"
    } else if cfg!(target_arch = "x86") {
        "i686"
    } else if cfg!(target_arch = "arm") {
        "armv7"
    } else if cfg!(target_arch = "riscv64") {
        "riscv64"
    } else {
        "x86_64"
    }
}

/// The counting request's URL: `endpoint/<system>/<processor>/<version>?d=…&m=…`.
fn count_url(endpoint: &Url, version: &str, count: Count) -> Url {
    let mut url = endpoint.clone();
    if let Ok(mut path) = url.path_segments_mut() {
        path.pop_if_empty().extend([system(), processor(), version]);
    }
    url.set_query(Some(&count.query()));
    url
}

/// Sends the counting request: a GET to `url` that follows no redirect, reads no answer and
/// gives up after `timeout`. Whether it was answered with a 2xx.
async fn send_count(url: Url, timeout: Duration) -> bool {
    // The TLS provider the updater uses, if it has not been set up yet.
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        let _ = rustls::crypto::ring::default_provider().install_default();
    }
    let Ok(client) = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(timeout)
        .build()
    else {
        return false;
    };
    match client.get(url.as_str()).send().await {
        Ok(response) => response.status().is_success(),
        Err(_) => false,
    }
}

/// How the running copy was installed.
fn install(app: &AppHandle) -> Install {
    let Ok(exe) = tauri::utils::platform::current_exe() else {
        return Install::Unbundled;
    };
    #[cfg(target_os = "macos")]
    {
        let _ = app;
        match gg_core::update::mac_bundle_of(&exe) {
            Some(bundle) => Install::MacBundle(bundle),
            None => Install::Unbundled,
        }
    }
    #[cfg(target_os = "linux")]
    {
        use tauri::utils::config::BundleType;
        let _ = exe;
        match tauri::utils::platform::bundle_type() {
            Some(BundleType::Deb | BundleType::Rpm) => Install::LinuxPackage,
            Some(BundleType::AppImage) => app
                .env()
                .appimage
                .map_or(Install::Unbundled, |p| Install::AppImage(p.into())),
            _ => Install::Unbundled,
        }
    }
    #[cfg(windows)]
    {
        use tauri::utils::config::BundleType;
        let _ = app;
        match (tauri::utils::platform::bundle_type(), exe.parent()) {
            (Some(BundleType::Nsis | BundleType::Msi), Some(dir)) => {
                Install::WindowsInstalled(dir.to_path_buf())
            }
            _ => Install::Unbundled,
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
    {
        let _ = (app, exe);
        Install::Unbundled
    }
}

/// The plugin's error, by what the user can make of it.
fn failure(error: Error) -> UpdateFailure {
    UpdateFailure::new(kind(&error), error.to_string())
}

fn kind(error: &Error) -> FailureKind {
    match error {
        Error::Reqwest(e) if e.is_decode() => FailureKind::BadManifest,
        Error::Reqwest(e) if e.is_status() => FailureKind::NotFound,
        Error::Reqwest(_) => FailureKind::Offline,
        // A download that did not answer 2xx; no release that answered with a manifest.
        Error::Network(_) | Error::ReleaseNotFound => FailureKind::NotFound,
        Error::Serialization(_) | Error::Semver(_) | Error::UrlParse(_) => FailureKind::BadManifest,
        Error::TargetNotFound(_) | Error::TargetsNotFound(_) => FailureKind::NoDownload,
        Error::Minisign(_)
        | Error::Base64(_)
        | Error::SignatureUtf8(_)
        | Error::SignedVersionMismatch { .. }
        | Error::MissingSignedVersion => FailureKind::Signature,
        Error::Io(_)
        | Error::TempDirNotOnSameMountPoint
        | Error::PreviousAppNotRestored(_)
        | Error::BinaryNotFoundInArchive
        | Error::TempDirNotFound
        | Error::AuthenticationFailed
        | Error::DebInstallFailed
        | Error::PackageInstallFailed
        | Error::InvalidUpdaterFormat => FailureKind::Install,
        _ => FailureKind::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead as _, BufReader, Write as _};
    use std::net::{TcpListener, TcpStream};
    use std::sync::Arc;
    use std::time::Instant;
    #[cfg(not(windows))]
    use tauri::test::MockRuntime;

    /// What a test server answers each request with.
    #[derive(Clone)]
    #[cfg_attr(windows, allow(dead_code))]
    enum Answer {
        /// A release manifest offering `version`.
        Manifest(&'static str),
        /// A redirect to this URL.
        Redirect(String),
        Status(u16),
        /// 200 with a body that is not JSON.
        NotJson,
        /// Nothing: the connection stays open, unanswered.
        Hang,
    }

    /// A server on 127.0.0.1 that answers every request alike and records each request's
    /// target (path and query).
    struct Server {
        url: String,
        seen: Arc<Mutex<Vec<String>>>,
    }

    impl Server {
        fn start(answer: Answer) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}", listener.local_addr().unwrap());
            let seen = Arc::new(Mutex::new(Vec::new()));
            let log = seen.clone();
            std::thread::spawn(move || {
                let mut held = Vec::new();
                for stream in listener.incoming() {
                    let Ok(stream) = stream else { return };
                    let target = request_target(&stream);
                    log.lock().unwrap().push(target);
                    match &answer {
                        Answer::Hang => held.push(stream),
                        answer => respond(stream, answer),
                    }
                }
            });
            Self { url, seen }
        }

        fn seen(&self) -> Vec<String> {
            self.seen.lock().unwrap().clone()
        }
    }

    /// The request's target, its headers read to the end.
    fn request_target(stream: &TcpStream) -> String {
        let mut reader = BufReader::new(stream);
        let mut line = String::new();
        reader.read_line(&mut line).unwrap_or(0);
        let target = line.split(' ').nth(1).unwrap_or("").to_owned();
        loop {
            let mut header = String::new();
            if reader.read_line(&mut header).unwrap_or(0) == 0 || header == "\r\n" {
                break;
            }
        }
        target
    }

    fn respond(mut stream: TcpStream, answer: &Answer) {
        let (status, extra, body) = match answer {
            Answer::Manifest(version) => (
                200,
                "Content-Type: application/json\r\n".to_owned(),
                format!(
                    r#"{{"version":"{version}","url":"https://example.invalid/gg.tar.gz","signature":"sig"}}"#
                ),
            ),
            Answer::Redirect(to) => (302, format!("Location: {to}\r\n"), String::new()),
            Answer::Status(code) => (*code, String::new(), String::new()),
            Answer::NotJson => (
                200,
                "Content-Type: text/html\r\n".to_owned(),
                "<html></html>".to_owned(),
            ),
            Answer::Hang => unreachable!(),
        };
        let _ = write!(
            stream,
            "HTTP/1.1 {status} X\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
    }

    /// A mock app whose update source is `github` (plain HTTP allowed, for 127.0.0.1). Not on
    /// Windows (see Cargo.toml).
    #[cfg(not(windows))]
    fn app(github: &str) -> tauri::App<MockRuntime> {
        let mut context = tauri::test::mock_context(tauri::test::noop_assets());
        context.config_mut().plugins.0.insert(
            "updater".to_owned(),
            serde_json::json!({
                "pubkey": "dGVzdA==",
                "endpoints": [format!("{github}/latest.json")],
                "dangerousInsecureTransportProtocol": true,
            }),
        );
        tauri::test::mock_builder()
            .plugin(tauri_plugin_updater::Builder::new().build())
            .build(context)
            .unwrap()
    }

    const FIRST: Count = Count {
        day: true,
        month: false,
    };

    /// The update check (GitHub only), as the backend runs it.
    #[cfg(not(windows))]
    fn check(app: &tauri::App<MockRuntime>) -> Option<String> {
        tauri::async_runtime::block_on(check_github(app.handle()))
            .unwrap_or_else(|e| panic!("the check failed: {e}"))
            .map(|u| u.version)
    }

    fn count_at(server: &Server, count: Count) -> Url {
        count_url(
            &Url::parse(&format!("{}/update", server.url)).unwrap(),
            "0.7.0",
            count,
        )
    }

    /// The counting request: a GET to the path with the system, processor and version and
    /// the flags as its query; taken when answered 2xx (204, or even a body, which is not
    /// read); not taken on an error, a redirect (not followed), no server or no answer.
    #[test]
    fn the_counting_request_is_sent_once_and_its_answer_is_not_read() {
        let elsewhere = Server::start(Answer::Manifest("99.0.0"));
        let cases = [
            ("204", Server::start(Answer::Status(204)), true),
            (
                "a manifest",
                Server::start(Answer::Manifest("99.0.0")),
                true,
            ),
            ("500", Server::start(Answer::Status(500)), false),
            (
                "a redirect",
                Server::start(Answer::Redirect(format!("{}/latest.json", elsewhere.url))),
                false,
            ),
            ("hang", Server::start(Answer::Hang), false),
        ];
        let want = format!("/update/{}/{}/0.7.0?d=1&m=0", system(), processor());
        for (case, server, taken) in &cases {
            let started = Instant::now();
            let got = tauri::async_runtime::block_on(send_count(
                count_at(server, FIRST),
                Duration::from_secs(1),
            ));
            assert_eq!(got, *taken, "{case}");
            assert!(started.elapsed() < Duration::from_secs(5), "{case}");
            assert_eq!(server.seen(), std::slice::from_ref(&want), "{case}");
        }
        assert!(elsewhere.seen().is_empty(), "the redirect was not followed");
        // No server there.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let closed =
            Url::parse(&format!("http://{}/update", listener.local_addr().unwrap())).unwrap();
        drop(listener);
        assert!(!tauri::async_runtime::block_on(send_count(
            count_url(&closed, "0.7.0", FIRST),
            Duration::from_secs(1)
        )));
    }

    /// Whatever the counting source answers (a manifest of a newer or an older version, a
    /// redirect to one, an error, or nothing), the check reports what GitHub says, and is not
    /// held up by it: it ends while the counting request still waits.
    #[test]
    #[cfg(not(windows))]
    fn the_counting_source_changes_nothing_about_the_check() {
        let github = Server::start(Answer::Manifest("5.0.0"));
        let app = app(&github.url);
        let newer = Server::start(Answer::Manifest("99.0.0"));
        let older = Server::start(Answer::Manifest("0.0.1"));
        let cases = [
            ("no count", None),
            ("newer", Some(Server::start(Answer::Manifest("99.0.0")))),
            ("older", Some(Server::start(Answer::Manifest("0.0.1")))),
            (
                "redirect to newer",
                Some(Server::start(Answer::Redirect(format!(
                    "{}/latest.json",
                    newer.url
                )))),
            ),
            (
                "redirect to older",
                Some(Server::start(Answer::Redirect(format!(
                    "{}/latest.json",
                    older.url
                )))),
            ),
            ("204", Some(Server::start(Answer::Status(204)))),
            ("500", Some(Server::start(Answer::Status(500)))),
            ("not json", Some(Server::start(Answer::NotJson))),
            ("hang", Some(Server::start(Answer::Hang))),
        ];
        for (n, (case, server)) in cases.iter().enumerate() {
            // Sent first, as gg-core does (on a task of its own), with a timeout longer than
            // the check takes here.
            let pending = server.as_ref().map(|server| {
                tauri::async_runtime::spawn(send_count(
                    count_at(server, FIRST),
                    Duration::from_secs(2),
                ))
            });
            assert_eq!(check(&app).as_deref(), Some("5.0.0"), "{case}");
            assert_eq!(github.seen().len(), n + 1, "{case}");
            if let Some(pending) = pending {
                let taken = tauri::async_runtime::block_on(pending).unwrap();
                assert_eq!(
                    taken,
                    ["newer", "older", "204", "not json"].contains(case),
                    "{case}"
                );
            }
        }
        assert!(newer.seen().is_empty() && older.seen().is_empty());
    }

    /// The check does not wait for a counting request that does not answer.
    #[test]
    #[cfg(not(windows))]
    fn a_hanging_count_does_not_hold_the_check_up() {
        let github = Server::start(Answer::Manifest("5.0.0"));
        let app = app(&github.url);
        let hang = Server::start(Answer::Hang);
        let count =
            tauri::async_runtime::spawn(send_count(count_at(&hang, FIRST), Duration::from_secs(4)));
        let started = Instant::now();
        assert_eq!(check(&app).as_deref(), Some("5.0.0"));
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "{:?}",
            started.elapsed()
        );
        assert!(!count.inner().is_finished(), "the count still waits");
        assert!(!tauri::async_runtime::block_on(count).unwrap());
    }

    #[test]
    fn the_counting_url_carries_the_flags_and_nothing_else() {
        let url = count_url(
            &Url::parse(crate::COUNT_ENDPOINT).unwrap(),
            "0.7.0",
            Count {
                day: false,
                month: false,
            },
        );
        assert_eq!(url.scheme(), "https");
        assert_eq!(url.host_str(), Some("gg.shakirul.com"));
        assert_eq!(
            url.path(),
            format!("/update/{}/{}/0.7.0", system(), processor())
        );
        assert_eq!(url.query(), Some("d=0&m=0"));
    }

    #[test]
    fn plugin_errors_are_told_by_what_they_mean() {
        assert_eq!(kind(&Error::ReleaseNotFound), FailureKind::NotFound);
        assert_eq!(
            kind(&Error::Network(
                "Download request failed with status: 404".into()
            )),
            FailureKind::NotFound
        );
        assert_eq!(
            kind(&Error::TargetsNotFound(vec!["linux-x86_64".into()])),
            FailureKind::NoDownload
        );
        assert_eq!(
            kind(&Error::SignedVersionMismatch {
                signed: "0.4.0".into(),
                announced: "0.4.1".into()
            }),
            FailureKind::Signature
        );
        assert_eq!(kind(&Error::MissingSignedVersion), FailureKind::Signature);
        assert_eq!(
            kind(&Error::SignatureUtf8("x".into())),
            FailureKind::Signature
        );
        assert_eq!(
            kind(&Error::Io(std::io::Error::from(
                std::io::ErrorKind::PermissionDenied
            ))),
            FailureKind::Install
        );
        assert_eq!(kind(&Error::InvalidUpdaterFormat), FailureKind::Install);
        assert_eq!(
            kind(&Error::Serialization(
                serde_json::from_str::<u8>("x").unwrap_err()
            )),
            FailureKind::BadManifest
        );
        assert_eq!(kind(&Error::EmptyEndpoints), FailureKind::Other);
        // A signature that cannot be read.
        let Err(e) = minisign_verify::Signature::decode("not a signature") else {
            panic!("decoded");
        };
        assert_eq!(kind(&Error::Minisign(e)), FailureKind::Signature);
    }
}

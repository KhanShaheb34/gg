//! gg's updater: Tauri's updater plugin behind gg-core's [`UpdateBackend`]. gg-core decides
//! when to check and what the user is told; this asks the one update source the app's config
//! names (`plugins.updater` in tauri.conf.json: GitHub's latest release's `latest.json`, over
//! HTTPS), downloads the offered version, has the plugin verify its signature against the
//! public key in that config, and on Restart puts it in place and restarts.
//!
//! A counted check (the setting on, the default) first asks the counting source,
//! [`crate::COUNT_ENDPOINT`] on gg.shakirul.com, with gg's version, system and processor in
//! the path and the day's and month's flags in the query; it counts the check and redirects
//! to the same `latest.json` on GitHub, so the file and its signature come from the one
//! place either way. Anything wrong there (no answer within [`COUNT_TIMEOUT`], an error, a
//! status that is not 2xx, a file that cannot be read) and the check asks GitHub itself, as
//! a check that is not counted does. The two are asked one after the other rather than as the
//! plugin's two endpoints: the plugin gives both one timeout, and it stops at a first answer
//! of 204 or of a 2xx body that is not JSON instead of trying the next.
//!
//! Nothing here can point the updater elsewhere: the endpoint and key are the config's, and
//! the counting source a constant, compiled into the app. (Performance builds can be given a
//! local test source; see `update_hook.rs`, compiled only with the `perf` feature.)

use std::sync::Mutex;
use std::time::Duration;

use gg_core::update::{
    BoxFuture, Checked, Count, FailureKind, Install, Offer, Progress, UpdateBackend, UpdateFailure,
    is_newer,
};
#[cfg(target_os = "linux")]
use tauri::Manager;
use tauri::{AppHandle, Runtime, Url};
use tauri_plugin_updater::{Error, Update, UpdaterExt};

/// How long the check may take.
const CHECK_TIMEOUT: Duration = Duration::from_secs(30);
/// How long the counting source may take, its redirect and GitHub's file included, before
/// the check goes to GitHub alone (which then has [`CHECK_TIMEOUT`]).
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

    fn check(&self, count: Option<Count>) -> BoxFuture<'_, Result<Checked, UpdateFailure>> {
        Box::pin(async move {
            let counting = count.and_then(|c| Some(counted_url(self.count_endpoint.as_ref()?, c)));
            let (update, counted) = check_sources(&self.app, counting, COUNT_TIMEOUT).await;
            let update = update.map_err(failure)?;
            let offer = update.as_ref().map(|u| Offer {
                version: u.version.clone(),
            });
            *lock(&self.offered) = update;
            Ok(Checked { offer, counted })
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

/// The counting source's URL for a check with these flags: `endpoint` with `d=…&m=…` as
/// its query (the plugin fills in the version, system and processor in its path).
fn counted_url(endpoint: &Url, count: Count) -> Url {
    let mut url = endpoint.clone();
    url.set_query(Some(&count.query()));
    url
}

/// Checks for an update: at `counting` first, when given, within `count_timeout`; if that
/// fails in any way, at the config's update source. The update, and whether the counting
/// source answered.
async fn check_sources<R: Runtime>(
    app: &AppHandle<R>,
    counting: Option<Url>,
    count_timeout: Duration,
) -> (Result<Option<Update>, Error>, bool) {
    if let Some(counting) = counting
        && let Ok(update) = look(app, Some(counting), count_timeout).await
    {
        return (Ok(update), true);
    }
    (look(app, None, CHECK_TIMEOUT).await, false)
}

/// One look for an update, at `counting` or (`None`) at the config's update source.
async fn look<R: Runtime>(
    app: &AppHandle<R>,
    counting: Option<Url>,
    timeout: Duration,
) -> Result<Option<Update>, Error> {
    let mut builder = app
        .updater_builder()
        // Strictly newer only, by gg-core's rule (never a downgrade or a pre-release).
        .version_comparator(|current, release| {
            is_newer(&current.to_string(), &release.version.to_string())
        })
        .timeout(timeout)
        // For the check and the download: a connection that does not open, or a download
        // that stops receiving, fails rather than waits.
        .configure_client(|client| {
            client
                .connect_timeout(CONNECT_TIMEOUT)
                .read_timeout(STALL_TIMEOUT)
        });
    if let Some(counting) = counting {
        builder = builder.endpoints(vec![counting])?;
    }
    builder.build()?.check().await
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
    use tauri::test::MockRuntime;

    /// What a test server answers each request with.
    #[derive(Clone)]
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

    /// A mock app whose update source is `github` (plain HTTP allowed, for 127.0.0.1).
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

    fn counting(server: &Server, count: Count) -> Url {
        let endpoint = Url::parse(&format!(
            "{}/update/{{{{target}}}}/{{{{arch}}}}/{{{{current_version}}}}",
            server.url
        ))
        .unwrap();
        counted_url(&endpoint, count)
    }

    const FIRST: Count = Count {
        day: true,
        month: false,
    };

    fn check(
        app: &tauri::App<MockRuntime>,
        counting: Option<Url>,
        count_timeout: Duration,
    ) -> (Option<String>, bool) {
        let (update, counted) =
            tauri::async_runtime::block_on(check_sources(app.handle(), counting, count_timeout));
        let update = update.unwrap_or_else(|e| panic!("the check failed: {e}"));
        (update.map(|u| u.version), counted)
    }

    /// Counted: the counting source is asked first, with the system, processor and version
    /// in the path and the flags in the query, and its redirect leads to the update source's
    /// file, which is what is offered.
    #[test]
    fn a_counted_check_asks_the_counting_source_which_redirects_to_github() {
        let github = Server::start(Answer::Manifest("99.0.0"));
        let count = Server::start(Answer::Redirect(format!("{}/latest.json", github.url)));
        let app = app(&github.url);
        let (offered, counted) = check(&app, Some(counting(&count, FIRST)), COUNT_TIMEOUT);
        assert_eq!(offered.as_deref(), Some("99.0.0"));
        assert!(counted);
        let version = app.package_info().version.to_string();
        let os = if cfg!(target_os = "macos") {
            "darwin"
        } else if cfg!(windows) {
            "windows"
        } else {
            "linux"
        };
        let arch = if cfg!(target_arch = "aarch64") {
            "aarch64"
        } else {
            "x86_64"
        };
        assert_eq!(
            count.seen(),
            [format!("/update/{os}/{arch}/{version}?d=1&m=0")]
        );
        assert_eq!(github.seen(), ["/latest.json"]);
    }

    /// Not counted (the setting off): the counting source is never asked; GitHub alone is.
    #[test]
    fn a_check_that_is_not_counted_asks_github_alone() {
        let github = Server::start(Answer::Manifest("99.0.0"));
        let count = Server::start(Answer::Redirect(format!("{}/latest.json", github.url)));
        let app = app(&github.url);
        let (offered, counted) = check(&app, None, COUNT_TIMEOUT);
        assert_eq!(offered.as_deref(), Some("99.0.0"));
        assert!(!counted);
        assert!(count.seen().is_empty());
        assert_eq!(github.seen(), ["/latest.json"]);
    }

    /// Whatever goes wrong at the counting source, the check asks GitHub and gets its answer,
    /// uncounted: no server there, an error status, a body that is not a manifest, or no
    /// answer at all (given up after the counting timeout).
    #[test]
    fn a_counting_source_that_fails_or_hangs_falls_back_to_github() {
        let github = Server::start(Answer::Manifest("99.0.0"));
        let app = app(&github.url);
        let closed = {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}", listener.local_addr().unwrap());
            drop(listener);
            Server {
                url,
                seen: Arc::default(),
            }
        };
        let cases = [
            ("no server", closed),
            ("500", Server::start(Answer::Status(500))),
            ("404", Server::start(Answer::Status(404))),
            ("not json", Server::start(Answer::NotJson)),
            ("hang", Server::start(Answer::Hang)),
        ];
        let timeout = Duration::from_secs(1);
        for (n, (case, server)) in cases.iter().enumerate() {
            let started = Instant::now();
            let (offered, counted) = check(&app, Some(counting(server, FIRST)), timeout);
            assert_eq!(offered.as_deref(), Some("99.0.0"), "{case}");
            assert!(!counted, "{case}");
            assert!(
                started.elapsed() < timeout + Duration::from_secs(5),
                "{case}: {:?}",
                started.elapsed()
            );
            assert_eq!(github.seen().len(), n + 1, "{case}: GitHub asked");
        }
        // The hanging one was asked, and given up on.
        assert_eq!(cases[4].1.seen().len(), 1);
    }

    /// Both failing: the check fails with GitHub's error, uncounted.
    #[test]
    fn when_github_fails_too_the_check_fails() {
        let github = Server::start(Answer::Status(500));
        let count = Server::start(Answer::Status(503));
        let app = app(&github.url);
        let (update, counted) = tauri::async_runtime::block_on(check_sources(
            app.handle(),
            Some(counting(&count, FIRST)),
            COUNT_TIMEOUT,
        ));
        assert!(
            matches!(update, Err(Error::ReleaseNotFound)),
            "{:?}",
            update.map(|u| u.map(|u| u.version))
        );
        assert!(!counted);
        assert_eq!(github.seen().len(), 1);
    }

    #[test]
    fn the_counting_url_carries_the_flags_and_nothing_else() {
        let endpoint = Url::parse(crate::COUNT_ENDPOINT).unwrap();
        let url = counted_url(
            &endpoint,
            Count {
                day: false,
                month: false,
            },
        );
        assert_eq!(url.host_str(), Some("gg.shakirul.com"));
        assert_eq!(url.scheme(), "https");
        assert_eq!(url.query(), Some("d=0&m=0"));
        assert_eq!(
            url.path(),
            "/update/%7B%7Btarget%7D%7D/%7B%7Barch%7D%7D/%7B%7Bcurrent_version%7D%7D"
        );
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

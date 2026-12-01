//! gg updating itself: whether a newer version exists, downloading it in the background, and
//! putting it in place when the user restarts.
//!
//! The work that touches the network and the app's own files is the transport's (the desktop
//! app drives Tauri's updater plugin; see `src-tauri/src/update.rs`), behind
//! [`UpdateBackend`]. What is decided here is the same everywhere: when to check (shortly
//! after the UI has shown its first rows, then about once a day by the wall clock, never while
//! a check or download runs), that only a strictly newer version is ever offered (no
//! downgrade, and no pre-release to a release build), whether this copy can replace itself
//! ([`blocker`]), and what the user is told, in plain words, in each state
//! ([`UpdateStatus`], sent to the UI as `update-changed` events).
//!
//! Counting ([`Count`]): with the setting on (Settings → About, on by default), each check
//! also sends one small request to gg.shakirul.com, at the same time and apart from it: gg's
//! version, system and processor, and whether it is this copy's first counted check of the
//! local day and of the month (`d=1`, `m=1`). Its answer is never used for the check, which
//! asks GitHub alone, as without counting: the count can neither delay nor fail nor change
//! what the check finds. gg keeps only the day of its last counted check ([`CountMemory`],
//! the store), never an identifier. Off, no such request is made.
//!
//! A check that fails is quiet: the status says why, and the next one is tried an hour later.
//! A download that is ready stays ready until the user restarts (or gg quits; it is looked for
//! again at the next start). gg never restarts by itself.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use serde::Serialize;
use tokio::sync::{Notify, watch};

use crate::error::{CoreError, ErrorCode, Result};
use crate::{EventSink, lock_ignoring_poison};

/// The event every change of [`UpdateStatus`] is sent as.
pub const EVENT: &str = "update-changed";

/// Where gg's downloads are, for a copy that cannot update itself.
pub const DOWNLOAD_PAGE: &str = crate::launch::HOME_PAGE;

/// A boxed future, as the backend's methods return them.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Called as a download goes: bytes received so far, and the total when the server said.
pub type Progress<'a> = Box<dyn FnMut(u64, Option<u64>) + Send + 'a>;

/// What a check found: a version the update source offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    pub version: String,
}

/// What a counted check says besides gg's version, system and processor: whether it is this
/// copy's first counted check of the local day, and of the calendar month. Summed by day (or
/// month), these are the copies that checked that day (or month), with nothing that tells
/// one copy from another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Count {
    pub day: bool,
    pub month: bool,
}

impl Count {
    /// The flags for a check on local day `today`, the last counted check having been on
    /// `last` (`YYYY-MM-DD`; none, or not a day: never). A clock set back counts the day
    /// again, as a new one.
    pub fn since(last: Option<&str>, today: chrono::NaiveDate) -> Self {
        use chrono::Datelike as _;
        let last = last.and_then(parse_day);
        Self {
            day: last != Some(today),
            month: last.map(|d| (d.year(), d.month())) != Some((today.year(), today.month())),
        }
    }

    /// The query the counting source reads: `d=1&m=0`.
    pub fn query(self) -> String {
        format!("d={}&m={}", u8::from(self.day), u8::from(self.month))
    }
}

/// A local day as gg writes it: `YYYY-MM-DD`.
pub fn day_text(day: chrono::NaiveDate) -> String {
    day.format("%Y-%m-%d").to_string()
}

fn parse_day(text: &str) -> Option<chrono::NaiveDate> {
    chrono::NaiveDate::parse_from_str(text, "%Y-%m-%d")
        .ok()
        .filter(|d| day_text(*d) == text)
}

/// Whether `text` is a day as gg writes it (`YYYY-MM-DD`, a real date).
pub fn is_day(text: &str) -> bool {
    parse_day(text).is_some()
}

/// Where the day of the last counted check is kept (the store; a fake in tests).
pub trait CountMemory: Send + Sync + 'static {
    fn last_counted(&self) -> Option<String>;
    /// Remembers `day` (`YYYY-MM-DD`); a failure to save is not the check's.
    fn set_last_counted(&self, day: &str);
}

/// Today, in local time.
pub type Today = Arc<dyn Fn() -> chrono::NaiveDate + Send + Sync>;

fn local_today() -> chrono::NaiveDate {
    chrono::Local::now().date_naive()
}

/// What does the work for [`Updates`]: the Tauri app's updater, or a fake in the devserver
/// and the tests.
pub trait UpdateBackend: Send + Sync + 'static {
    /// The running version.
    fn current_version(&self) -> String;
    /// Why this copy cannot replace itself, if it cannot.
    fn blocker(&self) -> Option<Blocker>;
    /// Asks the update source for the newest version: `None` when it is not newer.
    fn check(&self) -> BoxFuture<'_, std::result::Result<Option<Offer>, UpdateFailure>>;
    /// Sends the counting request for a check, with these flags; whether the counting source
    /// took it (a 2xx answer; nothing else of the answer is read). Run beside the check, never
    /// in its way. A backend without a counting source sends nothing.
    fn count(&self, count: Count) -> BoxFuture<'_, bool> {
        let _ = count;
        Box::pin(async { false })
    }
    /// Downloads `version` (the last check's offer) and verifies its signature; keeps it for
    /// [`UpdateBackend::install_and_restart`].
    fn download<'a>(
        &'a self,
        version: &'a str,
        progress: Progress<'a>,
    ) -> BoxFuture<'a, std::result::Result<(), UpdateFailure>>;
    /// Puts the downloaded `version` in place (verifying it again) and restarts gg; anything
    /// but that version, downloaded, is refused. Blocks; it returns only when that failed
    /// (or, in a fake, once it has been recorded).
    fn install_and_restart(&self, version: &str) -> std::result::Result<(), UpdateFailure>;
}

/// What went wrong, by what the user can make of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureKind {
    /// No answer: no network, the name did not resolve, the connection failed or timed out.
    Offline,
    /// The server answered, but not with the file (a 404, a 500).
    NotFound,
    /// The update information could not be read.
    BadManifest,
    /// The update information has no download for this system.
    NoDownload,
    /// The download's signature does not match gg's key, or was made for another version.
    Signature,
    /// The new version could not be put in place.
    Install,
    /// Anything else.
    Other,
}

/// A failed step: what kind, and the technical text (shown smaller, under the message).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateFailure {
    pub kind: FailureKind,
    pub detail: String,
}

impl UpdateFailure {
    pub fn new(kind: FailureKind, detail: impl Into<String>) -> Self {
        Self {
            kind,
            detail: detail.into(),
        }
    }
}

/// The step that failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Step {
    Check,
    Download,
    Install,
}

/// The message for the user when `step` (of `version`, for a download or install) failed
/// with `kind`: what failed, then why, each a sentence.
pub fn failure_message(step: Step, version: Option<&str>, kind: FailureKind) -> String {
    let what = match (step, version) {
        (Step::Check, _) | (_, None) => "Could not check for updates.".to_owned(),
        (Step::Download, Some(v)) => format!("Could not download gg {v}."),
        (Step::Install, Some(v)) => format!("Could not install gg {v}."),
    };
    let why = match (kind, step) {
        (FailureKind::Offline, _) => "GitHub could not be reached.",
        (FailureKind::NotFound, Step::Check) => {
            "GitHub has no update information for the latest release."
        }
        (FailureKind::NotFound, _) => "The download was not found.",
        (FailureKind::BadManifest, _) => "The update information is not in a form gg reads.",
        (FailureKind::NoDownload, _) => "The new version has no download for this system.",
        (FailureKind::Signature, _) => {
            "Its signature does not match gg’s, so nothing was installed."
        }
        (FailureKind::Install, _) => "Its files could not be put in place.",
        (FailureKind::Other, _) => "Something went wrong.",
    };
    format!("{what} {why}")
}

/// Why this copy of gg cannot replace itself. Then a newer version is only announced, with
/// a link to the download page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Blocker {
    /// macOS runs the app from a random, read-only place (App Translocation): it was opened
    /// where it was downloaded or from its disk image, with its quarantine still on.
    Translocated,
    /// Running from a mounted disk image.
    DiskImage,
    /// The folder the app is in (or the app bundle itself) cannot be written to.
    NotWritable(PathBuf),
    /// Installed by a Linux package (.deb, .rpm): only its package manager updates it.
    LinuxPackage,
    /// Not an installed release: a development build, or a bare executable.
    NotInstalled,
}

impl Blocker {
    /// Why, for the user.
    pub fn reason(&self) -> String {
        match self {
            Self::Translocated => "macOS runs this copy of gg from a temporary place, so it cannot update itself. Move gg to the Applications folder and open it from there.".to_owned(),
            Self::DiskImage => "gg is running from its disk image, so it cannot update itself. Drag gg to the Applications folder and open it from there.".to_owned(),
            Self::NotWritable(dir) => format!(
                "gg cannot update itself: it may not change {}.",
                dir.display()
            ),
            Self::LinuxPackage => "gg was installed from a package, which your package manager updates; only the AppImage updates itself.".to_owned(),
            Self::NotInstalled => "This copy of gg was not installed from a release, so it does not update itself.".to_owned(),
        }
    }
}

/// How the running copy of gg was installed, as the transport sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Install {
    /// macOS: the `.app` bundle the executable is in.
    MacBundle(PathBuf),
    /// Linux: the AppImage file.
    AppImage(PathBuf),
    /// Linux: from a .deb or .rpm package.
    LinuxPackage,
    /// Windows: installed by the installer; the folder the executable is in.
    WindowsInstalled(PathBuf),
    /// Anything else (a development build, an executable outside a bundle).
    Unbundled,
}

/// The `.app` bundle executable `exe` is in (`<x>.app/Contents/MacOS/<exe>`), if it is in one.
pub fn mac_bundle_of(exe: &Path) -> Option<PathBuf> {
    let macos = exe.parent()?;
    let contents = macos.parent()?;
    let bundle = contents.parent()?;
    let is = |p: &Path, name: &str| p.file_name().is_some_and(|n| n == name);
    let app = bundle
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("app"));
    (is(macos, "MacOS") && is(contents, "Contents") && app).then(|| bundle.to_path_buf())
}

/// Why `install` cannot replace itself, if it cannot. Looks at the file system: whether the
/// places the update must change can be written to.
pub fn blocker(install: &Install) -> Option<Blocker> {
    match install {
        Install::MacBundle(bundle) => {
            let text = bundle.to_string_lossy();
            if text.contains("/AppTranslocation/") {
                return Some(Blocker::Translocated);
            }
            let parent = bundle.parent().unwrap_or(Path::new("/"));
            // The bundle is swapped with the new one inside its folder: both are renamed, so
            // the folder and the bundle itself must be writable. The one that is not is named.
            let unwritable = if !writable_dir(parent) {
                parent
            } else if !writable_dir(bundle) {
                bundle.as_path()
            } else {
                return None;
            };
            if bundle.starts_with("/Volumes") {
                return Some(Blocker::DiskImage);
            }
            Some(Blocker::NotWritable(unwritable.to_path_buf()))
        }
        Install::AppImage(file) => {
            // The AppImage is moved aside and the new one written in its place.
            let parent = file.parent().unwrap_or(Path::new("/"));
            (!writable_dir(parent)).then(|| Blocker::NotWritable(parent.to_path_buf()))
        }
        Install::WindowsInstalled(dir) => {
            (!writable_dir(dir)).then(|| Blocker::NotWritable(dir.clone()))
        }
        Install::LinuxPackage => Some(Blocker::LinuxPackage),
        Install::Unbundled => Some(Blocker::NotInstalled),
    }
}

/// Whether the user may create and rename files in folder `dir`.
fn writable_dir(dir: &Path) -> bool {
    #[cfg(windows)]
    {
        // Folder attributes say nothing on Windows: try it.
        if !dir.is_dir() {
            return false;
        }
        let probe = dir.join(format!(".gg-update-probe-{}", std::process::id()));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&probe)
        {
            Ok(file) => {
                drop(file);
                let _ = std::fs::remove_file(&probe);
                true
            }
            Err(_) => false,
        }
    }
    #[cfg(not(windows))]
    {
        crate::cli::is_writable_dir(dir)
    }
}

/// Whether `offered` is a version to update `current` to: strictly newer by semantic
/// version precedence (build metadata does not count), and not a pre-release unless
/// `current` is one. Anything that is not a version is never newer.
pub fn is_newer(current: &str, offered: &str) -> bool {
    let parse = |v: &str| semver::Version::parse(v.trim().trim_start_matches('v')).ok();
    let (Some(current), Some(offered)) = (parse(current), parse(offered)) else {
        return false;
    };
    offered.cmp_precedence(&current).is_gt() && (offered.pre.is_empty() || !current.pre.is_empty())
}

/// Where updating stands, as the UI shows it (Settings → About and the notice).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "state",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum UpdateStatus {
    /// This build does not update itself (the browser build without a fake).
    Unavailable,
    /// Not checked yet.
    Idle,
    Checking,
    /// The newest version is this one, as of `checked_at_ms` (unix ms).
    UpToDate {
        checked_at_ms: u64,
    },
    Downloading {
        version: String,
        received: u64,
        total: Option<u64>,
    },
    /// Downloaded and verified: restarting puts it in place.
    Ready {
        version: String,
    },
    /// Being put in place; gg restarts next.
    Installing {
        version: String,
    },
    /// A newer version exists, but this copy cannot replace itself (`reason`); the user gets
    /// it from the download page.
    Available {
        version: String,
        reason: String,
    },
    Failed {
        step: Step,
        version: Option<String>,
        message: String,
        detail: Option<String>,
        at_ms: u64,
    },
}

/// When checks happen. Real values in [`Timing::default`]; the tests shorten them.
#[derive(Debug, Clone, Copy)]
pub struct Timing {
    /// From [`Updates::start`] to the first check.
    pub first_delay: Duration,
    /// How often the schedule looks whether a check is due (by the wall clock, so a machine
    /// that slept still checks once it wakes).
    pub tick: Duration,
    /// After a check that worked, the next one is due this much later.
    pub every: Duration,
    /// After one that failed.
    pub retry: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            first_delay: Duration::from_secs(3),
            tick: Duration::from_secs(10 * 60),
            every: Duration::from_secs(24 * 3600),
            retry: Duration::from_secs(3600),
        }
    }
}

/// The wall clock, unix ms.
pub type Clock = Arc<dyn Fn() -> u64 + Send + Sync>;

fn system_clock() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

struct State {
    status: UpdateStatus,
    /// The version downloaded and verified, waiting for a restart.
    ready: Option<String>,
    /// The setting: automatic checks.
    enabled: bool,
    /// The schedule runs.
    started: bool,
    /// A check, download or install runs.
    busy: bool,
    /// The check or download running was asked for by the user ("Check now"): the setting
    /// does not stop it.
    manual: bool,
    /// Stops the running automatic check's download (the setting was turned off).
    cancel: Option<watch::Sender<bool>>,
    /// When the next automatic check is due (unix ms); `None` once started: at once.
    due_ms: Option<u64>,
    /// The setting: checks are counted.
    counting: bool,
    /// The day of the last counted check, as remembered (kept here too, so that a store that
    /// cannot save does not count each check of the day as the day's first).
    last_counted: Option<String>,
    today: Today,
}

/// Updating, for one app: its state and its schedule.
pub struct Updates {
    backend: OnceLock<Arc<dyn UpdateBackend>>,
    memory: OnceLock<Arc<dyn CountMemory>>,
    /// Counting requests under way (tests wait for them).
    counting_now: std::sync::atomic::AtomicUsize,
    state: Mutex<State>,
    sink: Arc<dyn EventSink>,
    wake: Notify,
    timing: Timing,
    clock: Clock,
}

impl Updates {
    /// Updating with no backend yet (status `unavailable`); `enabled`: the setting.
    pub fn new(sink: Arc<dyn EventSink>, enabled: bool) -> Arc<Self> {
        Self::with(sink, enabled, Timing::default(), Arc::new(system_clock))
    }

    /// As [`Updates::new`], with its timing and clock given (tests).
    pub fn with(
        sink: Arc<dyn EventSink>,
        enabled: bool,
        timing: Timing,
        clock: Clock,
    ) -> Arc<Self> {
        Arc::new(Self {
            backend: OnceLock::new(),
            memory: OnceLock::new(),
            counting_now: std::sync::atomic::AtomicUsize::new(0),
            state: Mutex::new(State {
                status: UpdateStatus::Unavailable,
                ready: None,
                enabled,
                started: false,
                busy: false,
                manual: false,
                cancel: None,
                due_ms: None,
                counting: false,
                last_counted: None,
                today: Arc::new(local_today),
            }),
            sink,
            wake: Notify::new(),
            timing,
            clock,
        })
    }

    /// Gives updating its backend (once; later ones are ignored): the status is then `idle`.
    pub fn set_backend(&self, backend: Arc<dyn UpdateBackend>) {
        if self.backend.set(backend).is_ok() {
            self.set_status(UpdateStatus::Idle);
        }
    }

    pub fn status(&self) -> UpdateStatus {
        self.lock().status.clone()
    }

    /// Gives counting its memory (once; later ones are ignored), and reads the day of the
    /// last counted check from it.
    pub fn set_count_memory(&self, memory: Arc<dyn CountMemory>) {
        let last = memory.last_counted();
        if self.memory.set(memory).is_ok() {
            self.lock().last_counted = last;
        }
    }

    /// Turns counting on or off (the setting): from the next check on.
    pub fn set_counting(&self, on: bool) {
        self.lock().counting = on;
    }

    /// Whether checks are counted, as applied (tests).
    #[cfg(any(test, feature = "testutil"))]
    pub fn counting(&self) -> bool {
        self.lock().counting
    }

    /// What "today" is (tests).
    #[cfg(any(test, feature = "testutil"))]
    pub fn set_today(&self, today: Today) {
        self.lock().today = today;
    }

    /// Waits until no counting request is under way, the day it counted saved (tests).
    #[cfg(any(test, feature = "testutil"))]
    pub async fn counts_settled(&self) {
        while self.counting_now.load(std::sync::atomic::Ordering::SeqCst) > 0 {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    }

    /// Sends the counting request for a check on a task of its own, so that the check never
    /// waits for it. The day is taken as counted at once (a check meanwhile is not the day's
    /// first), and given back if the counting source did not take it, so that the next check
    /// carries the same flags again; it is saved only when it changes and was taken.
    fn count_beside(self: &Arc<Self>, backend: Arc<dyn UpdateBackend>, state: &mut State) {
        if !state.counting {
            return;
        }
        let today = (state.today)();
        let flags = Count::since(state.last_counted.as_deref(), today);
        let day = day_text(today);
        let before = state.last_counted.replace(day.clone());
        let this = self.clone();
        this.counting_now
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        tokio::spawn(async move {
            let taken = backend.count(flags).await;
            if !taken {
                let mut state = this.lock();
                if state.last_counted.as_deref() == Some(day.as_str()) {
                    state.last_counted = before;
                }
            } else if before.as_deref() != Some(day.as_str())
                && let Some(memory) = this.memory.get().cloned()
            {
                // Saved off the async workers (the store writes its file).
                let _ = tokio::task::spawn_blocking(move || memory.set_last_counted(&day)).await;
            }
            this.counting_now
                .fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
        });
    }

    /// Starts the schedule (once; later calls do nothing): the first check after
    /// `Timing::first_delay` if checks are on, then whenever one is due. Call inside a Tokio
    /// runtime, once the UI has shown its first rows, so the check never slows the start.
    pub fn start(self: &Arc<Self>) {
        {
            let mut state = self.lock();
            if state.started || self.backend.get().is_none() {
                return;
            }
            state.started = true;
        }
        let this = Arc::downgrade(self);
        let timing = self.timing;
        tokio::spawn(async move {
            tokio::time::sleep(timing.first_delay).await;
            loop {
                let Some(updates) = this.upgrade() else {
                    return;
                };
                if updates.due() {
                    updates.check(false).await;
                }
                let woken = updates.clone();
                drop(updates);
                let _ = tokio::time::timeout(timing.tick, woken.wake.notified()).await;
            }
        });
    }

    /// Turns automatic checks on or off (the setting). Turned on, a check that is due runs
    /// now. Turned off, an automatic check that runs starts no download, and the download of
    /// one stops; what the user asked for ("Check now") goes on.
    pub fn set_enabled(&self, enabled: bool) {
        let mut state = self.lock();
        state.enabled = enabled;
        if !enabled
            && state.busy
            && !state.manual
            && let Some(cancel) = &state.cancel
        {
            let _ = cancel.send(true);
        }
        drop(state);
        if enabled {
            self.wake.notify_one();
        }
    }

    /// Whether automatic checks are on (tests).
    #[cfg(any(test, feature = "testutil"))]
    pub fn automatic(&self) -> bool {
        self.lock().enabled
    }

    /// Whether an automatic check should run now: by the wall clock, its time has come, or
    /// it is further off than any interval sets it, by more than an hour (the clock was set
    /// back since; a small correction is not that).
    fn due(&self) -> bool {
        let state = self.lock();
        let now = (self.clock)();
        let longest = (self.timing.every.max(self.timing.retry) + Duration::from_secs(3600))
            .as_millis() as u64;
        state.enabled
            && !state.busy
            && state
                .due_ms
                .is_none_or(|due| now >= due || due - now > longest)
    }

    /// "Check now": checks on a task of its own (a caller that goes away does not stop it),
    /// whatever the setting. Nothing happens while a check, download or install runs.
    pub fn check_soon(self: &Arc<Self>) {
        let this = self.clone();
        tokio::spawn(async move { this.check(true).await });
    }

    /// Checks for a newer version and, when there is one this copy can install, downloads
    /// it. `manual`: the user asked; otherwise it is an automatic check, which the setting
    /// stops (it starts no download once the setting is off, and its download stops). Nothing
    /// happens while a check, download or install runs, or without a backend.
    pub async fn check(self: &Arc<Self>, manual: bool) {
        let Some(backend) = self.backend.get().cloned() else {
            return;
        };
        let mut cancelled = {
            let mut state = self.lock();
            if state.busy || (!manual && !state.enabled) {
                return;
            }
            // A check happens: counted beside it, when the setting is on.
            self.count_beside(backend.clone(), &mut state);
            state.busy = true;
            state.manual = manual;
            let (tx, rx) = watch::channel(false);
            state.cancel = Some(tx);
            // A ready download stays shown while the source is asked again.
            if state.ready.is_none() {
                state.status = UpdateStatus::Checking;
            }
            self.publish(&state);
            rx
        };
        let outcome = backend.check().await;
        let now = (self.clock)();
        let current = backend.current_version();
        let offer = match outcome {
            Err(failure) => {
                let mut state = self.lock();
                state.due_ms = Some(now + self.timing.retry.as_millis() as u64);
                self.end_run(&mut state);
                // A failed look again leaves a ready download ready.
                state.status = match (state.ready.clone(), !manual && !state.enabled) {
                    (Some(version), _) => UpdateStatus::Ready { version },
                    (None, true) => UpdateStatus::Idle,
                    (None, false) => failed(Step::Check, None, &failure, now),
                };
                self.publish(&state);
                return;
            }
            Ok(offer) => offer.filter(|o| is_newer(&current, &o.version)),
        };
        // Whether this copy can install it: the file system is looked at, off the async
        // workers.
        let blocker = match offer {
            Some(_) => {
                let backend = backend.clone();
                tokio::task::spawn_blocking(move || backend.blocker())
                    .await
                    .ok()
                    .flatten()
            }
            None => None,
        };
        // The version to download, decided with the state held.
        let download = {
            let mut state = self.lock();
            state.due_ms = Some(now + self.timing.every.as_millis() as u64);
            let download = match (&offer, blocker) {
                // An automatic check whose setting went off meanwhile: nothing more.
                _ if !manual && !state.enabled => {
                    if state.ready.is_none() {
                        state.status = UpdateStatus::Idle;
                    }
                    None
                }
                (None, _) => {
                    state.ready = None;
                    state.status = UpdateStatus::UpToDate { checked_at_ms: now };
                    None
                }
                (Some(offer), Some(blocker)) => {
                    // What was downloaded before is no longer offered to install.
                    state.ready = None;
                    state.status = UpdateStatus::Available {
                        version: offer.version.clone(),
                        reason: blocker.reason(),
                    };
                    None
                }
                (Some(offer), None) if state.ready.as_deref() == Some(offer.version.as_str()) => {
                    state.status = UpdateStatus::Ready {
                        version: offer.version.clone(),
                    };
                    None
                }
                (Some(offer), None) => {
                    // Another version than the one downloaded before: only the new one may
                    // be installed, once it is downloaded.
                    state.ready = None;
                    state.status = UpdateStatus::Downloading {
                        version: offer.version.clone(),
                        received: 0,
                        total: None,
                    };
                    Some(offer.version.clone())
                }
            };
            if download.is_none() {
                self.end_run(&mut state);
            }
            self.publish(&state);
            download
        };
        let Some(version) = download else { return };
        let mut shown = Shown::default();
        let progress: Progress<'_> = Box::new(|received, total| {
            if !shown.worth_showing(received, total) {
                return;
            }
            let mut state = self.lock();
            if matches!(&state.status, UpdateStatus::Downloading { version: v, .. } if *v == version)
            {
                state.status = UpdateStatus::Downloading {
                    version: version.clone(),
                    received,
                    total,
                };
                self.publish(&state);
            }
        });
        let stop = async {
            // Only a `true` stops it (the sender lives until the run ends).
            while cancelled.changed().await.is_ok() {
                if *cancelled.borrow() {
                    return;
                }
            }
            std::future::pending::<()>().await
        };
        let downloaded = tokio::select! {
            downloaded = backend.download(&version, progress) => Some(downloaded),
            () = stop => None,
        };
        let now = (self.clock)();
        let mut state = self.lock();
        self.end_run(&mut state);
        match downloaded {
            // Stopped: the setting went off. Nothing is ready.
            None => state.status = UpdateStatus::Idle,
            Some(Ok(())) => {
                state.ready = Some(version.clone());
                state.status = UpdateStatus::Ready { version };
            }
            Some(Err(failure)) => {
                // Tried again with the next check, an hour on.
                state.due_ms = Some(now + self.timing.retry.as_millis() as u64);
                state.status = failed(Step::Download, Some(&version), &failure, now);
            }
        }
        self.publish(&state);
    }

    /// The running check or download has ended.
    fn end_run(&self, state: &mut State) {
        state.busy = false;
        state.manual = false;
        state.cancel = None;
    }

    /// Puts the ready version in place and restarts gg (blocks: call off the async
    /// runtime). `BadRequest` when nothing is ready or something else runs; when the install
    /// fails, the status says so and the error is returned.
    pub fn install_and_restart(&self) -> Result<()> {
        let backend = self.backend.get().cloned();
        let version = {
            let mut state = self.lock();
            // Only the version the status shows as ready, downloaded by this run of gg.
            let version = match (&backend, &state.ready, &state.status) {
                (Some(_), Some(ready), UpdateStatus::Ready { version })
                    if !state.busy && ready == version =>
                {
                    version.clone()
                }
                _ => {
                    return Err(CoreError::new(
                        ErrorCode::BadRequest,
                        "No update is ready to install.",
                    ));
                }
            };
            state.busy = true;
            state.status = UpdateStatus::Installing {
                version: version.clone(),
            };
            self.publish(&state);
            version
        };
        let Some(backend) = backend else {
            unreachable!("checked above")
        };
        let outcome = backend.install_and_restart(&version);
        let mut state = self.lock();
        state.busy = false;
        match outcome {
            Ok(()) => Ok(()),
            Err(failure) => {
                // Downloaded again with the next check.
                state.ready = None;
                let now = (self.clock)();
                state.due_ms = Some(now + self.timing.retry.as_millis() as u64);
                state.status = failed(Step::Install, Some(&version), &failure, now);
                self.publish(&state);
                let message = failure_message(Step::Install, Some(&version), failure.kind);
                Err(CoreError::new(ErrorCode::Io, message).with_detail(failure.detail))
            }
        }
    }

    fn set_status(&self, status: UpdateStatus) {
        let mut state = self.lock();
        state.status = status;
        self.publish(&state);
    }

    /// Sends the status as an event with the state held, so that events go out in the order
    /// the status changed (the sink only queues them).
    fn publish(&self, state: &State) {
        if let Ok(payload) = serde_json::to_value(&state.status) {
            self.sink.emit(EVENT, payload);
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        lock_ignoring_poison(&self.state)
    }
}

fn failed(step: Step, version: Option<&str>, failure: &UpdateFailure, now: u64) -> UpdateStatus {
    UpdateStatus::Failed {
        step,
        version: version.map(str::to_owned),
        message: failure_message(step, version, failure.kind),
        detail: (!failure.detail.is_empty()).then(|| failure.detail.clone()),
        at_ms: now,
    }
}

/// Which download progress is worth an event: each whole percent, or each half megabyte
/// when the size is not known.
#[derive(Default)]
struct Shown {
    last: Option<u64>,
}

impl Shown {
    fn worth_showing(&mut self, received: u64, total: Option<u64>) -> bool {
        let step = match total {
            Some(total) if total > 0 => received.saturating_mul(100) / total,
            _ => received / (512 * 1024),
        };
        if self.last == Some(step) {
            return false;
        }
        self.last = Some(step);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::RecordingSink;
    use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

    #[test]
    fn only_a_strictly_newer_version_is_newer() {
        for (current, offered) in [
            ("0.4.0", "0.4.1"),
            ("0.4.0", "0.5.0"),
            ("0.4.0", "1.0.0"),
            ("0.4.0", "v0.4.1"),
            ("0.4.9", "0.4.10"),
            ("0.4.0-beta.1", "0.4.0"),
            ("0.4.0-beta.1", "0.4.0-beta.2"),
        ] {
            assert!(is_newer(current, offered), "{offered} over {current}");
        }
        for (current, offered) in [
            ("0.4.0", "0.4.0"),
            ("0.4.0", "v0.4.0"),
            ("0.4.1", "0.4.0"),
            ("1.0.0", "0.9.9"),
            ("0.4.10", "0.4.9"),
            // Build metadata is not a newer version.
            ("0.4.0", "0.4.0+1"),
            // A release build is never offered a pre-release.
            ("0.4.0", "0.5.0-rc.1"),
            ("0.4.0", "0.4.0-rc.1"),
            ("0.4.0-beta.2", "0.4.0-beta.1"),
            // Not versions.
            ("0.4.0", ""),
            ("0.4.0", "latest"),
            ("0.4.0", "0.5"),
            ("", "0.5.0"),
        ] {
            assert!(!is_newer(current, offered), "{offered} over {current}");
        }
    }

    #[test]
    fn the_bundle_of_a_mac_executable() {
        assert_eq!(
            mac_bundle_of(Path::new("/Applications/gg.app/Contents/MacOS/gg-desktop")),
            Some(PathBuf::from("/Applications/gg.app"))
        );
        assert_eq!(
            mac_bundle_of(Path::new("/tmp/x/My Apps/gg.app/Contents/MacOS/gg-desktop")),
            Some(PathBuf::from("/tmp/x/My Apps/gg.app"))
        );
        for exe in [
            "/repo/target/release/gg-desktop",
            "/Applications/gg.app/Contents/Resources/gg",
            "/x/gg/Contents/MacOS/gg-desktop",
            "gg-desktop",
        ] {
            assert_eq!(mac_bundle_of(Path::new(exe)), None, "{exe}");
        }
    }

    #[test]
    fn packages_and_development_builds_do_not_update_themselves() {
        assert_eq!(blocker(&Install::LinuxPackage), Some(Blocker::LinuxPackage));
        assert_eq!(blocker(&Install::Unbundled), Some(Blocker::NotInstalled));
    }

    #[test]
    fn a_translocated_app_does_not_update_itself() {
        let bundle =
            PathBuf::from("/private/var/folders/ab/xyz/T/AppTranslocation/1234-5678/d/gg.app");
        assert_eq!(
            blocker(&Install::MacBundle(bundle)),
            Some(Blocker::Translocated)
        );
    }

    #[test]
    fn an_app_in_a_writable_folder_updates_itself() {
        let dir = tempfile::tempdir().unwrap();
        let bundle = dir.path().join("gg.app");
        std::fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
        assert_eq!(blocker(&Install::MacBundle(bundle)), None);
        let appimage = dir.path().join("gg.AppImage");
        std::fs::write(&appimage, "x").unwrap();
        assert_eq!(blocker(&Install::AppImage(appimage)), None);
        assert_eq!(
            blocker(&Install::WindowsInstalled(dir.path().to_path_buf())),
            None
        );
    }

    #[test]
    fn a_missing_folder_is_not_writable() {
        let dir = tempfile::tempdir().unwrap();
        let gone = dir.path().join("gone");
        assert_eq!(
            blocker(&Install::WindowsInstalled(gone.clone())),
            Some(Blocker::NotWritable(gone.clone()))
        );
        assert_eq!(
            blocker(&Install::AppImage(gone.join("gg.AppImage"))),
            Some(Blocker::NotWritable(gone))
        );
    }

    /// A folder (or bundle) the user may not change: the app stays as it is and says why.
    /// (Root may write anywhere, so this is checked only when the tests do not run as root.)
    #[cfg(unix)]
    #[test]
    fn an_app_in_a_read_only_folder_does_not_update_itself() {
        use std::os::unix::fs::PermissionsExt;
        // SAFETY: getuid has no preconditions.
        if unsafe { libc::getuid() } == 0 {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let apps = dir.path().join("Applications");
        let bundle = apps.join("gg.app");
        std::fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
        let mode =
            |p: &Path, m: u32| std::fs::set_permissions(p, std::fs::Permissions::from_mode(m));
        mode(&apps, 0o555).unwrap();
        let in_read_only = blocker(&Install::MacBundle(bundle.clone()));
        mode(&apps, 0o755).unwrap();
        mode(&bundle, 0o555).unwrap();
        let read_only_bundle = blocker(&Install::MacBundle(bundle.clone()));
        mode(&bundle, 0o755).unwrap();
        assert_eq!(in_read_only, Some(Blocker::NotWritable(apps.clone())));
        // The bundle itself, named as such.
        assert_eq!(read_only_bundle, Some(Blocker::NotWritable(bundle.clone())));
        let image = std::fs::write(apps.join("gg.AppImage"), "x");
        image.unwrap();
        mode(&apps, 0o555).unwrap();
        let appimage = blocker(&Install::AppImage(apps.join("gg.AppImage")));
        mode(&apps, 0o755).unwrap();
        assert_eq!(appimage, Some(Blocker::NotWritable(apps)));
    }

    #[test]
    fn every_blocker_says_why_in_a_sentence() {
        for b in [
            Blocker::Translocated,
            Blocker::DiskImage,
            Blocker::NotWritable(PathBuf::from("/Applications")),
            Blocker::LinuxPackage,
            Blocker::NotInstalled,
        ] {
            let reason = b.reason();
            assert!(reason.ends_with('.'), "{reason}");
            // A capital, or a name that is written in lower case (gg, macOS).
            assert!(
                reason.chars().next().unwrap().is_uppercase()
                    || reason.starts_with("gg ")
                    || reason.starts_with("macOS "),
                "{reason}"
            );
        }
        assert_eq!(
            Blocker::NotWritable(PathBuf::from("/Applications")).reason(),
            "gg cannot update itself: it may not change /Applications."
        );
    }

    #[test]
    fn failures_say_what_failed_and_why() {
        assert_eq!(
            failure_message(Step::Check, None, FailureKind::Offline),
            "Could not check for updates. GitHub could not be reached."
        );
        assert_eq!(
            failure_message(Step::Check, None, FailureKind::NotFound),
            "Could not check for updates. GitHub has no update information for the latest release."
        );
        assert_eq!(
            failure_message(Step::Download, Some("0.4.1"), FailureKind::Signature),
            "Could not download gg 0.4.1. Its signature does not match gg’s, so nothing was installed."
        );
        assert_eq!(
            failure_message(Step::Install, Some("0.4.1"), FailureKind::Install),
            "Could not install gg 0.4.1. Its files could not be put in place."
        );
        assert_eq!(
            failure_message(Step::Download, Some("0.4.1"), FailureKind::NotFound),
            "Could not download gg 0.4.1. The download was not found."
        );
    }

    #[test]
    fn download_progress_is_shown_by_whole_percents() {
        let mut shown = Shown::default();
        let total = Some(1000);
        let seen: Vec<u64> = [0, 5, 9, 10, 15, 20, 999, 1000]
            .into_iter()
            .filter(|&r| shown.worth_showing(r, total))
            .collect();
        assert_eq!(seen, [0, 10, 20, 999, 1000]);
        let mut unknown = Shown::default();
        let half = 512 * 1024;
        let seen: Vec<u64> = [1, 2, half, half + 1, 2 * half]
            .into_iter()
            .filter(|&r| unknown.worth_showing(r, None))
            .collect();
        assert_eq!(seen, [1, half, 2 * half]);
    }

    /// A backend that answers as the test says, and counts what it was asked.
    struct Fake {
        current: String,
        check: Mutex<std::result::Result<Option<Offer>, UpdateFailure>>,
        download: Mutex<std::result::Result<(), UpdateFailure>>,
        install: Mutex<std::result::Result<(), UpdateFailure>>,
        blocker: Mutex<Option<Blocker>>,
        checks: AtomicUsize,
        downloads: Mutex<Vec<String>>,
        installs: AtomicUsize,
        installed: Mutex<Vec<String>>,
        /// When set, a check (or download) waits for it before it answers.
        check_gate: Mutex<Option<Arc<Notify>>>,
        download_gate: Mutex<Option<Arc<Notify>>>,
        /// The flags of each counting request, oldest first.
        counts: Mutex<Vec<Count>>,
        /// Whether the counting source takes them.
        counted: Mutex<bool>,
        /// When set, a counting request waits for a permit before it answers.
        count_gate: Mutex<Option<Arc<tokio::sync::Semaphore>>>,
    }

    impl Fake {
        fn new(current: &str) -> Arc<Self> {
            Arc::new(Self {
                current: current.to_owned(),
                check: Mutex::new(Ok(None)),
                download: Mutex::new(Ok(())),
                install: Mutex::new(Ok(())),
                blocker: Mutex::new(None),
                checks: AtomicUsize::new(0),
                downloads: Mutex::new(Vec::new()),
                installs: AtomicUsize::new(0),
                installed: Mutex::new(Vec::new()),
                check_gate: Mutex::new(None),
                download_gate: Mutex::new(None),
                counts: Mutex::new(Vec::new()),
                counted: Mutex::new(true),
                count_gate: Mutex::new(None),
            })
        }

        fn offers(&self, version: &str) {
            *self.check.lock().unwrap() = Ok(Some(Offer {
                version: version.to_owned(),
            }));
        }
    }

    impl UpdateBackend for Fake {
        fn current_version(&self) -> String {
            self.current.clone()
        }
        fn blocker(&self) -> Option<Blocker> {
            self.blocker.lock().unwrap().clone()
        }
        fn check(&self) -> BoxFuture<'_, std::result::Result<Option<Offer>, UpdateFailure>> {
            self.checks.fetch_add(1, Ordering::SeqCst);
            let answer = self.check.lock().unwrap().clone();
            let gate = self.check_gate.lock().unwrap().clone();
            Box::pin(async move {
                if let Some(gate) = gate {
                    gate.notified().await;
                }
                answer
            })
        }
        fn count(&self, count: Count) -> BoxFuture<'_, bool> {
            self.counts.lock().unwrap().push(count);
            let taken = *self.counted.lock().unwrap();
            let gate = self.count_gate.lock().unwrap().clone();
            Box::pin(async move {
                if let Some(gate) = gate {
                    let _ = gate.acquire().await;
                }
                taken
            })
        }
        fn download<'a>(
            &'a self,
            version: &'a str,
            mut progress: Progress<'a>,
        ) -> BoxFuture<'a, std::result::Result<(), UpdateFailure>> {
            self.downloads.lock().unwrap().push(version.to_owned());
            let answer = self.download.lock().unwrap().clone();
            let gate = self.download_gate.lock().unwrap().clone();
            Box::pin(async move {
                progress(0, Some(100));
                progress(50, Some(100));
                if let Some(gate) = gate {
                    gate.notified().await;
                }
                progress(100, Some(100));
                answer
            })
        }
        fn install_and_restart(&self, version: &str) -> std::result::Result<(), UpdateFailure> {
            self.installs.fetch_add(1, Ordering::SeqCst);
            self.installed.lock().unwrap().push(version.to_owned());
            self.install.lock().unwrap().clone()
        }
    }

    fn updates(
        fake: &Arc<Fake>,
        enabled: bool,
    ) -> (Arc<Updates>, Arc<RecordingSink>, Arc<AtomicU64>) {
        let sink = Arc::new(RecordingSink::default());
        let now = Arc::new(AtomicU64::new(1_000_000));
        let clock = {
            let now = now.clone();
            Arc::new(move || now.load(Ordering::SeqCst))
        };
        let updates = Updates::with(sink.clone(), enabled, Timing::default(), clock);
        updates.set_backend(fake.clone());
        (updates, sink, now)
    }

    fn statuses(sink: &RecordingSink) -> Vec<String> {
        sink.events()
            .into_iter()
            .filter(|(n, _)| n == EVENT)
            .map(|(_, v)| v["state"].as_str().unwrap().to_owned())
            .collect()
    }

    #[tokio::test]
    async fn without_a_backend_updating_is_unavailable() {
        let sink = Arc::new(RecordingSink::default());
        let updates = Updates::new(sink.clone(), true);
        assert_eq!(updates.status(), UpdateStatus::Unavailable);
        updates.check(true).await;
        updates.start();
        assert_eq!(updates.status(), UpdateStatus::Unavailable);
        assert!(updates.install_and_restart().is_err());
        assert!(sink.events().is_empty());
    }

    #[tokio::test]
    async fn the_same_or_an_older_version_is_never_offered() {
        let fake = Fake::new("0.4.0");
        let (updates, _, _) = updates(&fake, true);
        assert_eq!(updates.status(), UpdateStatus::Idle);
        for offered in ["0.4.0", "0.3.9", "0.4.0+build", "0.5.0-rc.1", "nonsense"] {
            fake.offers(offered);
            updates.check(true).await;
            assert_eq!(
                updates.status(),
                UpdateStatus::UpToDate {
                    checked_at_ms: 1_000_000
                },
                "{offered}"
            );
        }
        assert!(fake.downloads.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_newer_version_is_downloaded_then_ready_then_installed() {
        let fake = Fake::new("0.4.0");
        let (updates, sink, _) = updates(&fake, true);
        fake.offers("0.4.1");
        updates.check(true).await;
        assert_eq!(
            updates.status(),
            UpdateStatus::Ready {
                version: "0.4.1".into()
            }
        );
        assert_eq!(*fake.downloads.lock().unwrap(), ["0.4.1"]);
        assert_eq!(
            statuses(&sink),
            [
                "idle",
                "checking",
                "downloading",
                "downloading",
                "downloading",
                "downloading",
                "ready"
            ]
        );
        let progress: Vec<_> = sink
            .events()
            .into_iter()
            .filter(|(_, v)| v["state"] == "downloading")
            .map(|(_, v)| (v["received"].as_u64(), v["total"].as_u64()))
            .collect();
        assert_eq!(
            progress,
            [
                (Some(0), None),
                (Some(0), Some(100)),
                (Some(50), Some(100)),
                (Some(100), Some(100))
            ]
        );
        // Asked again: still ready, not downloaded twice.
        updates.check(true).await;
        assert_eq!(fake.downloads.lock().unwrap().len(), 1);
        assert!(matches!(updates.status(), UpdateStatus::Ready { .. }));
        updates.install_and_restart().unwrap();
        assert_eq!(fake.installs.load(Ordering::SeqCst), 1);
        assert_eq!(
            updates.status(),
            UpdateStatus::Installing {
                version: "0.4.1".into()
            }
        );
    }

    #[tokio::test]
    async fn a_newer_version_than_the_ready_one_is_downloaded() {
        let fake = Fake::new("0.4.0");
        let (updates, _, _) = updates(&fake, true);
        fake.offers("0.4.1");
        updates.check(true).await;
        fake.offers("0.4.2");
        updates.check(true).await;
        assert_eq!(*fake.downloads.lock().unwrap(), ["0.4.1", "0.4.2"]);
        assert_eq!(
            updates.status(),
            UpdateStatus::Ready {
                version: "0.4.2".into()
            }
        );
    }

    #[tokio::test]
    async fn a_failed_check_is_quiet_and_retried_an_hour_on() {
        let fake = Fake::new("0.4.0");
        let (updates, sink, now) = updates(&fake, true);
        *fake.check.lock().unwrap() = Err(UpdateFailure::new(
            FailureKind::Offline,
            "error sending request",
        ));
        assert!(updates.due());
        updates.check(true).await;
        match updates.status() {
            UpdateStatus::Failed {
                step,
                version,
                message,
                detail,
                at_ms,
            } => {
                assert_eq!(step, Step::Check);
                assert_eq!(version, None);
                assert_eq!(
                    message,
                    "Could not check for updates. GitHub could not be reached."
                );
                assert_eq!(detail.as_deref(), Some("error sending request"));
                assert_eq!(at_ms, 1_000_000);
            }
            other => panic!("{other:?}"),
        }
        // Only the status event: nothing else for the user.
        assert!(sink.events().iter().all(|(n, _)| n == EVENT));
        assert!(!updates.due());
        now.fetch_add(3_599_999, Ordering::SeqCst);
        assert!(!updates.due());
        now.fetch_add(1, Ordering::SeqCst);
        assert!(updates.due());
    }

    #[tokio::test]
    async fn after_a_good_check_the_next_is_due_a_day_on() {
        let fake = Fake::new("0.4.0");
        let (updates, _, now) = updates(&fake, true);
        updates.check(true).await;
        assert!(!updates.due());
        now.fetch_add(24 * 3600 * 1000 - 1, Ordering::SeqCst);
        assert!(!updates.due());
        now.fetch_add(1, Ordering::SeqCst);
        assert!(updates.due());
        updates.set_enabled(false);
        assert!(!updates.due(), "no automatic check while they are off");
        updates.set_enabled(true);
        assert!(updates.due());
    }

    #[tokio::test]
    async fn a_failed_check_leaves_a_ready_download_ready() {
        let fake = Fake::new("0.4.0");
        let (updates, _, _) = updates(&fake, true);
        fake.offers("0.4.1");
        updates.check(true).await;
        *fake.check.lock().unwrap() = Err(UpdateFailure::new(FailureKind::Offline, "x"));
        updates.check(true).await;
        assert_eq!(
            updates.status(),
            UpdateStatus::Ready {
                version: "0.4.1".into()
            }
        );
        updates.install_and_restart().unwrap();
    }

    #[tokio::test]
    async fn a_bad_signature_installs_nothing() {
        let fake = Fake::new("0.4.0");
        let (updates, _, _) = updates(&fake, true);
        fake.offers("0.4.1");
        *fake.download.lock().unwrap() = Err(UpdateFailure::new(
            FailureKind::Signature,
            "the signature does not verify",
        ));
        updates.check(true).await;
        match updates.status() {
            UpdateStatus::Failed { step, message, .. } => {
                assert_eq!(step, Step::Download);
                assert!(
                    message.starts_with("Could not download gg 0.4.1."),
                    "{message}"
                );
            }
            other => panic!("{other:?}"),
        }
        let refused = updates.install_and_restart().unwrap_err();
        assert_eq!(refused.code, ErrorCode::BadRequest);
        assert_eq!(fake.installs.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn a_copy_that_cannot_update_itself_only_says_a_version_is_available() {
        let fake = Fake::new("0.4.0");
        let (updates, _, _) = updates(&fake, true);
        *fake.blocker.lock().unwrap() = Some(Blocker::LinuxPackage);
        updates.check(true).await;
        assert!(matches!(updates.status(), UpdateStatus::UpToDate { .. }));
        fake.offers("0.4.1");
        updates.check(true).await;
        assert_eq!(
            updates.status(),
            UpdateStatus::Available {
                version: "0.4.1".into(),
                reason: Blocker::LinuxPackage.reason(),
            }
        );
        assert!(fake.downloads.lock().unwrap().is_empty());
        assert!(updates.install_and_restart().is_err());
        assert_eq!(fake.installs.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn a_failed_install_says_so_and_downloads_again_later() {
        let fake = Fake::new("0.4.0");
        let (updates, _, _) = updates(&fake, true);
        fake.offers("0.4.1");
        updates.check(true).await;
        *fake.install.lock().unwrap() = Err(UpdateFailure::new(
            FailureKind::Install,
            "Permission denied",
        ));
        let err = updates.install_and_restart().unwrap_err();
        assert_eq!(err.code, ErrorCode::Io);
        assert_eq!(
            err.message,
            "Could not install gg 0.4.1. Its files could not be put in place."
        );
        assert!(matches!(
            updates.status(),
            UpdateStatus::Failed {
                step: Step::Install,
                ..
            }
        ));
        updates.check(true).await;
        assert_eq!(fake.downloads.lock().unwrap().len(), 2);
    }

    #[test]
    fn statuses_are_sent_as_the_ui_reads_them() {
        let json = |s: UpdateStatus| serde_json::to_value(s).unwrap();
        assert_eq!(
            json(UpdateStatus::UpToDate { checked_at_ms: 5 }),
            serde_json::json!({"state": "upToDate", "checkedAtMs": 5})
        );
        assert_eq!(
            json(UpdateStatus::Downloading {
                version: "1.0.0".into(),
                received: 1,
                total: None
            }),
            serde_json::json!({"state": "downloading", "version": "1.0.0", "received": 1, "total": null})
        );
        assert_eq!(
            json(UpdateStatus::Failed {
                step: Step::Download,
                version: Some("1.0.0".into()),
                message: "m".into(),
                detail: None,
                at_ms: 2
            }),
            serde_json::json!({"state": "failed", "step": "download", "version": "1.0.0", "message": "m", "detail": null, "atMs": 2})
        );
    }

    /// The schedule: nothing before the first delay, then a check; the next only once due.
    #[tokio::test(start_paused = true)]
    async fn checks_run_after_the_first_delay_and_when_due() {
        let fake = Fake::new("0.4.0");
        let (updates, _, now) = updates(&fake, true);
        updates.start();
        updates.start();
        tokio::time::sleep(Duration::from_millis(2_900)).await;
        assert_eq!(fake.checks.load(Ordering::SeqCst), 0);
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(fake.checks.load(Ordering::SeqCst), 1);
        // Hours pass by the timer, but by the wall clock it is not yet due.
        tokio::time::sleep(Duration::from_secs(5 * 3600)).await;
        assert_eq!(fake.checks.load(Ordering::SeqCst), 1);
        // A day later by the wall clock (the machine slept): the next tick checks.
        now.fetch_add(24 * 3600 * 1000, Ordering::SeqCst);
        tokio::time::sleep(Duration::from_secs(10 * 60)).await;
        assert_eq!(fake.checks.load(Ordering::SeqCst), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn with_checks_off_none_runs_until_they_are_turned_on() {
        let fake = Fake::new("0.4.0");
        let (updates, _, _) = updates(&fake, false);
        updates.start();
        tokio::time::sleep(Duration::from_secs(3 * 24 * 3600)).await;
        assert_eq!(fake.checks.load(Ordering::SeqCst), 0);
        assert_eq!(updates.status(), UpdateStatus::Idle);
        updates.set_enabled(true);
        tokio::time::sleep(Duration::from_millis(10)).await;
        assert_eq!(fake.checks.load(Ordering::SeqCst), 1);
    }

    /// Waits until `f` holds (a few ms of real time at most per step).
    async fn until(f: impl Fn() -> bool) {
        for _ in 0..500 {
            if f() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
        panic!("never");
    }

    #[tokio::test]
    async fn an_automatic_check_starts_no_download_once_the_setting_is_off() {
        let fake = Fake::new("0.4.0");
        let (updates, _, _) = updates(&fake, true);
        fake.offers("0.4.1");
        let gate = Arc::new(Notify::new());
        *fake.check_gate.lock().unwrap() = Some(gate.clone());
        let run = tokio::spawn({
            let updates = updates.clone();
            async move { updates.check(false).await }
        });
        until(|| fake.checks.load(Ordering::SeqCst) == 1).await;
        updates.set_enabled(false);
        gate.notify_one();
        run.await.unwrap();
        assert!(fake.downloads.lock().unwrap().is_empty());
        assert_eq!(updates.status(), UpdateStatus::Idle);
        // Claimed after the setting went off: it does not even ask.
        updates.check(false).await;
        assert_eq!(fake.checks.load(Ordering::SeqCst), 1);
        // The user's "Check now" is not stopped by the setting.
        *fake.check_gate.lock().unwrap() = None;
        updates.check(true).await;
        assert_eq!(*fake.downloads.lock().unwrap(), ["0.4.1"]);
    }

    #[tokio::test]
    async fn turning_the_setting_off_stops_an_automatic_download_only() {
        let fake = Fake::new("0.4.0");
        let (updates, _, _) = updates(&fake, true);
        fake.offers("0.4.1");
        let gate = Arc::new(Notify::new());
        *fake.download_gate.lock().unwrap() = Some(gate.clone());
        let run = tokio::spawn({
            let updates = updates.clone();
            async move { updates.check(false).await }
        });
        until(|| {
            matches!(
                updates.status(),
                UpdateStatus::Downloading { received: 50, .. }
            )
        })
        .await;
        updates.set_enabled(false);
        run.await.unwrap();
        assert_eq!(updates.status(), UpdateStatus::Idle);
        assert_eq!(
            updates.install_and_restart().unwrap_err().code,
            ErrorCode::BadRequest,
            "nothing is ready"
        );
        // A download the user asked for goes on when the setting goes off.
        let manual = tokio::spawn({
            let updates = updates.clone();
            async move { updates.check(true).await }
        });
        until(|| {
            matches!(
                updates.status(),
                UpdateStatus::Downloading { received: 50, .. }
            )
        })
        .await;
        updates.set_enabled(false);
        gate.notify_one();
        manual.await.unwrap();
        assert_eq!(
            updates.status(),
            UpdateStatus::Ready {
                version: "0.4.1".into()
            }
        );
    }

    #[tokio::test]
    async fn a_download_is_installable_only_while_the_status_shows_it_ready() {
        let fake = Fake::new("0.4.0");
        let (updates, _, _) = updates(&fake, true);
        fake.offers("0.4.1");
        updates.check(true).await;
        // Then this copy can no longer install itself: the download is not installable.
        *fake.blocker.lock().unwrap() = Some(Blocker::DiskImage);
        updates.check(true).await;
        assert!(matches!(updates.status(), UpdateStatus::Available { .. }));
        assert_eq!(
            updates.install_and_restart().unwrap_err().code,
            ErrorCode::BadRequest
        );
        // Ready again, then a newer version is offered whose download fails: the older one
        // is not installed either.
        *fake.blocker.lock().unwrap() = None;
        updates.check(true).await;
        assert!(matches!(updates.status(), UpdateStatus::Ready { .. }));
        fake.offers("0.4.2");
        *fake.download.lock().unwrap() = Err(UpdateFailure::new(FailureKind::Offline, "x"));
        updates.check(true).await;
        assert!(matches!(updates.status(), UpdateStatus::Failed { .. }));
        assert_eq!(
            updates.install_and_restart().unwrap_err().code,
            ErrorCode::BadRequest
        );
        assert!(fake.installed.lock().unwrap().is_empty());
        // The version installed is the one shown ready.
        *fake.download.lock().unwrap() = Ok(());
        updates.check(true).await;
        updates.install_and_restart().unwrap();
        assert_eq!(*fake.installed.lock().unwrap(), ["0.4.2"]);
    }

    #[tokio::test]
    async fn a_clock_set_back_does_not_put_the_next_check_off() {
        let fake = Fake::new("0.4.0");
        let (updates, _, now) = updates(&fake, true);
        // The clock is a year ahead when it checks, then put right.
        now.fetch_add(365 * 24 * 3600 * 1000, Ordering::SeqCst);
        updates.check(true).await;
        assert!(!updates.due());
        now.fetch_sub(365 * 24 * 3600 * 1000, Ordering::SeqCst);
        assert!(
            updates.due(),
            "a check due more than a day ahead is due now"
        );
        // A small correction back (the clock synced) does not make it due.
        updates.check(true).await;
        now.fetch_sub(10 * 60 * 1000, Ordering::SeqCst);
        assert!(!updates.due());
        // Within the interval, as usual, not yet.
        now.fetch_add(23 * 3600 * 1000, Ordering::SeqCst);
        assert!(!updates.due());
    }

    /// Every status change is one event, in order, the last one what the status is.
    #[tokio::test]
    async fn events_follow_the_status_in_order() {
        let fake = Fake::new("0.4.0");
        let (updates, sink, _) = updates(&fake, true);
        fake.offers("0.4.1");
        let runs: Vec<_> = (0..8)
            .map(|_| {
                let updates = updates.clone();
                tokio::spawn(async move { updates.check(true).await })
            })
            .collect();
        for run in runs {
            run.await.unwrap();
        }
        let last = sink.events().last().unwrap().1.clone();
        assert_eq!(last, serde_json::to_value(updates.status()).unwrap());
    }

    fn day(y: i32, m: u32, d: u32) -> chrono::NaiveDate {
        chrono::NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn the_flags_say_the_first_check_of_the_day_and_of_the_month() {
        let count = |last: Option<&str>, today| {
            let c = Count::since(last, today);
            (c.day, c.month)
        };
        // Never counted (or a day that cannot be read): both.
        assert_eq!(count(None, day(2026, 12, 1)), (true, true));
        assert_eq!(count(Some("nonsense"), day(2026, 12, 1)), (true, true));
        assert_eq!(count(Some("2026-12-1"), day(2026, 12, 1)), (true, true));
        // The same day: neither.
        assert_eq!(count(Some("2026-12-01"), day(2026, 12, 1)), (false, false));
        // Another day of the same month: the day only.
        assert_eq!(count(Some("2026-12-01"), day(2026, 12, 31)), (true, false));
        // The next month, the same month a year on, the next year: both.
        assert_eq!(count(Some("2026-11-30"), day(2026, 12, 1)), (true, true));
        assert_eq!(count(Some("2025-12-01"), day(2026, 12, 1)), (true, true));
        assert_eq!(count(Some("2026-12-31"), day(2027, 1, 1)), (true, true));
        // A clock set back within the month: a new day, not a new month.
        assert_eq!(count(Some("2026-12-20"), day(2026, 12, 3)), (true, false));
        assert_eq!(
            Count {
                day: true,
                month: false
            }
            .query(),
            "d=1&m=0"
        );
        assert_eq!(
            Count {
                day: true,
                month: true
            }
            .query(),
            "d=1&m=1"
        );
        assert!(is_day("2026-02-28"));
        for text in ["2026-02-30", "2026-2-28", "26-02-28", "2026-02-28 ", ""] {
            assert!(!is_day(text), "{text:?}");
        }
        assert_eq!(day_text(day(2027, 1, 5)), "2027-01-05");
    }

    #[derive(Default)]
    struct Memory(Mutex<Vec<String>>);

    impl CountMemory for Memory {
        fn last_counted(&self) -> Option<String> {
            self.0.lock().unwrap().last().cloned()
        }
        fn set_last_counted(&self, day: &str) {
            self.0.lock().unwrap().push(day.to_owned());
        }
    }

    /// The flags each counting request carries follow the local day: the first of a day and
    /// of a month say so, the others not; only a request the counting source took is
    /// remembered. A check that fails still happened: it is counted.
    #[tokio::test]
    async fn checks_carry_the_day_s_and_the_month_s_flags_across_days() {
        let fake = Fake::new("0.4.0");
        let (updates, _, _) = updates(&fake, true);
        let memory = Arc::new(Memory::default());
        updates.set_count_memory(memory.clone());
        updates.set_counting(true);
        let today = Arc::new(Mutex::new(day(2026, 11, 30)));
        updates.set_today({
            let today = today.clone();
            Arc::new(move || *today.lock().unwrap())
        });
        let flags = |day: bool, month: bool| Count { day, month };
        let mut expected = Vec::new();
        let mut check = async |on: chrono::NaiveDate, want| {
            *today.lock().unwrap() = on;
            updates.check(true).await;
            updates.counts_settled().await;
            expected.push(want);
            assert_eq!(*fake.counts.lock().unwrap(), expected, "{on}");
        };
        check(day(2026, 11, 30), flags(true, true)).await;
        check(day(2026, 11, 30), flags(false, false)).await;
        check(day(2026, 12, 1), flags(true, true)).await;
        check(day(2026, 12, 2), flags(true, false)).await;
        check(day(2026, 12, 2), flags(false, false)).await;
        // The counting source does not take it: the day is not remembered, and the next
        // request says the same.
        *fake.counted.lock().unwrap() = false;
        check(day(2026, 12, 3), flags(true, false)).await;
        check(day(2026, 12, 3), flags(true, false)).await;
        *fake.counted.lock().unwrap() = true;
        check(day(2026, 12, 3), flags(true, false)).await;
        check(day(2026, 12, 3), flags(false, false)).await;
        // A check that fails is counted all the same.
        *fake.check.lock().unwrap() = Err(UpdateFailure::new(FailureKind::Offline, "down"));
        check(day(2027, 1, 1), flags(true, true)).await;
        check(day(2027, 1, 1), flags(false, false)).await;
        assert_eq!(fake.checks.load(Ordering::SeqCst), 11);
        assert_eq!(
            *memory.0.lock().unwrap(),
            [
                "2026-11-30",
                "2026-12-01",
                "2026-12-02",
                "2026-12-03",
                "2027-01-01"
            ]
        );
    }

    /// Off, no counting request is made and nothing is remembered; turned on again, it goes
    /// on from the day remembered (here, by an earlier run). The checks happen either way.
    #[tokio::test]
    async fn counting_off_sends_nothing_and_remembers_nothing() {
        let fake = Fake::new("0.4.0");
        let (updates, _, _) = updates(&fake, true);
        let memory = Arc::new(Memory::default());
        memory.set_last_counted("2026-12-01");
        updates.set_count_memory(memory.clone());
        updates.set_today(Arc::new(|| day(2026, 12, 1)));
        // Off until the setting says otherwise.
        assert!(!updates.counting());
        updates.check(true).await;
        updates.set_counting(true);
        updates.check(true).await;
        updates.set_counting(false);
        updates.check(true).await;
        updates.set_today(Arc::new(|| day(2026, 12, 2)));
        updates.check(true).await;
        updates.set_counting(true);
        updates.check(true).await;
        updates.counts_settled().await;
        assert_eq!(fake.checks.load(Ordering::SeqCst), 5);
        assert_eq!(
            *fake.counts.lock().unwrap(),
            [
                Count {
                    day: false,
                    month: false
                },
                Count {
                    day: true,
                    month: false
                },
            ]
        );
        assert_eq!(*memory.0.lock().unwrap(), ["2026-12-01", "2026-12-02"]);
    }

    /// The counting request never holds the check up: a check, and the next, end while it
    /// waits; meanwhile the day counts as counted, and it is given back when the request was
    /// not taken. Only a check that happens sends one (none while another runs).
    #[tokio::test]
    async fn the_count_never_holds_the_check_up() {
        let fake = Fake::new("0.4.0");
        let (updates, _, _) = updates(&fake, true);
        updates.set_counting(true);
        updates.set_today(Arc::new(|| day(2026, 12, 1)));
        let gate = Arc::new(tokio::sync::Semaphore::new(0));
        *fake.count_gate.lock().unwrap() = Some(gate.clone());
        *fake.counted.lock().unwrap() = false;
        fake.offers("0.4.1");
        updates.check(true).await;
        assert_eq!(
            updates.status(),
            UpdateStatus::Ready {
                version: "0.4.1".into()
            },
            "checked and downloaded while the count waits"
        );
        updates.check(true).await;
        // The requests run on tasks of their own: wait until both have started (they then
        // wait at the gate), however the runtime orders them.
        for _ in 0..2000 {
            if fake.counts.lock().unwrap().len() >= 2 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        let counts = fake.counts.lock().unwrap().clone();
        assert_eq!(
            counts,
            [
                Count {
                    day: true,
                    month: true
                },
                Count {
                    day: false,
                    month: false
                }
            ]
        );
        // Neither is taken: the day is given back, and the next check is the day's first.
        gate.add_permits(2);
        updates.counts_settled().await;
        *fake.count_gate.lock().unwrap() = None;
        *fake.counted.lock().unwrap() = true;
        updates.check(true).await;
        updates.counts_settled().await;
        assert_eq!(
            fake.counts.lock().unwrap()[2],
            Count {
                day: true,
                month: true
            }
        );
        // A check that does not happen (an automatic one with checks off) sends nothing.
        updates.set_enabled(false);
        updates.check(false).await;
        updates.counts_settled().await;
        assert_eq!(fake.counts.lock().unwrap().len(), 3);
    }
}

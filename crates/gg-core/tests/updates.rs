//! Updating gg through `Core::dispatch`: the commands the UI calls, with a fake backend in
//! place of the app's updater (the network and the app's files are never touched).

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gg_core::error::ErrorCode;
use gg_core::testutil::{RecordingSink, TestRepo};
use gg_core::update::{
    Blocker, BoxFuture, Count, Offer, Progress, UpdateBackend, UpdateFailure, is_newer,
};
use gg_core::{Core, CoreError};
use serde_json::{Value, json};

mod common;
use common::{create_branch, in_wt};

const TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Default)]
struct Fake {
    offer: Mutex<Option<String>>,
    blocker: Mutex<Option<Blocker>>,
    checks: AtomicUsize,
    installs: AtomicUsize,
    /// When set, an install waits for a message, then answers with it (`true`: it worked).
    install_gate: Mutex<Option<std::sync::mpsc::Receiver<bool>>>,
    /// The flags of each counting request, oldest first.
    counts: Mutex<Vec<Count>>,
    /// The counting source does not take them.
    count_down: std::sync::atomic::AtomicBool,
}

impl UpdateBackend for Fake {
    fn current_version(&self) -> String {
        "0.4.0".into()
    }
    fn blocker(&self) -> Option<Blocker> {
        self.blocker.lock().unwrap().clone()
    }
    fn check(&self) -> BoxFuture<'_, Result<Option<Offer>, UpdateFailure>> {
        self.checks.fetch_add(1, Ordering::SeqCst);
        let offer = self
            .offer
            .lock()
            .unwrap()
            .clone()
            .map(|version| Offer { version });
        Box::pin(async move { Ok(offer) })
    }
    fn count(&self, count: Count) -> BoxFuture<'_, bool> {
        self.counts.lock().unwrap().push(count);
        let taken = !self.count_down.load(Ordering::SeqCst);
        Box::pin(async move { taken })
    }
    fn download<'a>(
        &'a self,
        _version: &'a str,
        mut progress: Progress<'a>,
    ) -> BoxFuture<'a, Result<(), UpdateFailure>> {
        Box::pin(async move {
            progress(10, Some(10));
            Ok(())
        })
    }
    fn install_and_restart(&self, _version: &str) -> Result<(), UpdateFailure> {
        self.installs.fetch_add(1, Ordering::SeqCst);
        let gate = self.install_gate.lock().unwrap().take();
        match gate.map(|g| g.recv().unwrap_or(false)) {
            Some(false) => Err(UpdateFailure::new(
                gg_core::update::FailureKind::Install,
                "Permission denied",
            )),
            _ => Ok(()),
        }
    }
}

struct H {
    core: Arc<Core>,
    sink: Arc<RecordingSink>,
    _config: tempfile::TempDir,
}

async fn harness(fake: Option<Arc<Fake>>) -> H {
    let config = tempfile::tempdir().unwrap();
    let sink = Arc::new(RecordingSink::default());
    let core = Core::new(config.path().to_path_buf(), None, sink.clone())
        .await
        .unwrap();
    if let Some(fake) = fake {
        core.set_update_backend(fake);
    }
    H {
        core,
        sink,
        _config: config,
    }
}

impl H {
    async fn call(&self, cmd: &str, args: Value) -> Value {
        self.core
            .dispatch(cmd, args)
            .await
            .unwrap_or_else(|e| panic!("{cmd}: {e:?}"))
    }

    async fn fail(&self, cmd: &str) -> CoreError {
        self.core.dispatch(cmd, json!({})).await.unwrap_err()
    }

    async fn wait_state(&self, state: &str) -> Value {
        self.sink
            .wait_for(TIMEOUT, |n, v| n == "update-changed" && v["state"] == state)
            .await
            .unwrap_or_else(|| panic!("no {state}: {:?}", self.sink.events()))
            .1
    }
}

#[tokio::test]
async fn without_a_backend_updating_is_unavailable() {
    let h = harness(None).await;
    assert_eq!(
        h.call("update_status", json!({})).await,
        json!({"state": "unavailable"})
    );
    assert_eq!(
        h.call("start_update_checks", json!({})).await,
        json!({"state": "unavailable"})
    );
    h.call("check_for_updates", json!({})).await;
    assert_eq!(
        h.fail("restart_to_update").await.code,
        ErrorCode::BadRequest
    );
    // The commands take no arguments.
    let bad = h
        .core
        .dispatch("update_status", json!({"x": 1}))
        .await
        .unwrap_err();
    assert_eq!(bad.code, ErrorCode::BadRequest);
}

#[tokio::test]
async fn check_now_finds_downloads_and_restarts() {
    let fake = Arc::new(Fake::default());
    *fake.offer.lock().unwrap() = Some("0.4.1".into());
    let h = harness(Some(fake.clone())).await;
    assert_eq!(
        h.call("update_status", json!({})).await,
        json!({"state": "idle"})
    );
    h.call("check_for_updates", json!({})).await;
    let ready = h.wait_state("ready").await;
    assert_eq!(ready["version"], "0.4.1");
    assert_eq!(h.call("update_status", json!({})).await, ready);
    h.call("restart_to_update", json!({})).await;
    assert_eq!(fake.installs.load(Ordering::SeqCst), 1);
    assert_eq!(
        h.call("update_status", json!({})).await["state"],
        "installing"
    );
}

#[tokio::test]
async fn a_copy_that_cannot_update_itself_only_announces() {
    let fake = Arc::new(Fake::default());
    *fake.offer.lock().unwrap() = Some("0.5.0".into());
    *fake.blocker.lock().unwrap() = Some(Blocker::Translocated);
    let h = harness(Some(fake.clone())).await;
    h.call("check_for_updates", json!({})).await;
    let available = h.wait_state("available").await;
    assert_eq!(available["version"], "0.5.0");
    assert_eq!(available["reason"], Blocker::Translocated.reason());
    assert_eq!(
        h.fail("restart_to_update").await.code,
        ErrorCode::BadRequest
    );
    assert_eq!(fake.installs.load(Ordering::SeqCst), 0);
}

/// The setting turns the automatic checks off: started, nothing is asked for; "Check now"
/// still works.
#[tokio::test(start_paused = true)]
async fn automatic_checks_follow_the_setting() {
    let fake = Arc::new(Fake::default());
    let h = harness(Some(fake.clone())).await;
    let settings = h
        .call(
            "update_settings",
            json!({"patch": {"checkForUpdates": false}}),
        )
        .await;
    assert_eq!(settings["checkForUpdates"], false);
    h.call("start_update_checks", json!({})).await;
    tokio::time::sleep(Duration::from_secs(48 * 3600)).await;
    assert_eq!(fake.checks.load(Ordering::SeqCst), 0);
    h.call("check_for_updates", json!({})).await;
    h.wait_state("upToDate").await;
    assert_eq!(fake.checks.load(Ordering::SeqCst), 1);
    // Back to the defaults: on.
    let settings = h.call("restore_default_settings", json!({})).await;
    assert_eq!(settings["checkForUpdates"], true);
}

/// Waits until `fake` has been asked `n` checks, the last one has ended, and so has any
/// counting request beside it.
async fn checked(h: &H, fake: &Fake, n: usize) {
    let deadline = tokio::time::Instant::now() + TIMEOUT;
    while fake.checks.load(Ordering::SeqCst) < n
        || h.call("update_status", json!({})).await["state"] == "checking"
    {
        assert!(tokio::time::Instant::now() < deadline, "no check {n}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    h.core.update_counts_settled().await;
}

/// Counting the checks: on by default, one counting request beside each check with the
/// first-of-the-day and first-of-the-month flags; turned off in Settings, the next check (no
/// restart) sends none, and the setting and the day of the last counted check are kept for
/// the next start, which goes on from that day. Nothing else is written.
#[tokio::test]
async fn counting_follows_its_setting_at_once_and_is_kept() {
    let config = tempfile::tempdir().unwrap();
    let start = |fake: Arc<Fake>| {
        let dir = config.path().to_path_buf();
        async move {
            let sink = Arc::new(RecordingSink::default());
            let core = Core::new(dir, None, sink.clone()).await.unwrap();
            core.set_update_today(Arc::new(|| {
                chrono::NaiveDate::from_ymd_opt(2026, 12, 1).unwrap()
            }));
            core.set_update_backend(fake);
            H {
                core,
                sink,
                _config: tempfile::tempdir().unwrap(),
            }
        }
    };
    let flags = |day, month| Count { day, month };
    let stored = || -> Value {
        serde_json::from_str(&std::fs::read_to_string(config.path().join("state.json")).unwrap())
            .unwrap()
    };

    let fake = Arc::new(Fake::default());
    let h = start(fake.clone()).await;
    assert!(h.core.update_checks_counted());
    assert_eq!(
        h.call("get_app_state", json!({})).await["settings"]["countUsage"],
        true
    );
    h.call("check_for_updates", json!({})).await;
    checked(&h, &fake, 1).await;
    assert_eq!(stored()["lastCountedCheck"], "2026-12-01");
    h.call("check_for_updates", json!({})).await;
    checked(&h, &fake, 2).await;
    let settings = h
        .call("update_settings", json!({"patch": {"countUsage": false}}))
        .await;
    assert_eq!(settings["countUsage"], false);
    assert!(!h.core.update_checks_counted());
    h.call("check_for_updates", json!({})).await;
    checked(&h, &fake, 3).await;
    assert_eq!(fake.checks.load(Ordering::SeqCst), 3);
    assert_eq!(
        *fake.counts.lock().unwrap(),
        [flags(true, true), flags(false, false)]
    );
    assert_eq!(stored()["settings"]["countUsage"], false);
    drop(h);

    // The next start: still off; turned on, the day remembered goes on.
    let fake = Arc::new(Fake::default());
    let h = start(fake.clone()).await;
    assert!(!h.core.update_checks_counted());
    h.call("check_for_updates", json!({})).await;
    checked(&h, &fake, 1).await;
    h.call("update_settings", json!({"patch": {"countUsage": true}}))
        .await;
    h.call("check_for_updates", json!({})).await;
    checked(&h, &fake, 2).await;
    assert_eq!(*fake.counts.lock().unwrap(), [flags(false, false)]);
    // Back to the defaults: on.
    h.call("update_settings", json!({"patch": {"countUsage": false}}))
        .await;
    let settings = h.call("restore_default_settings", json!({})).await;
    assert_eq!(settings["countUsage"], true);
    assert!(h.core.update_checks_counted());
    // What the file holds for it: the setting and the day, nothing that names this copy.
    let file = stored();
    let keys: Vec<&String> = file.as_object().unwrap().keys().collect();
    assert!(
        keys.iter().all(|k| [
            "recents",
            "session",
            "settings",
            "repoPrefs",
            "lastCountedCheck"
        ]
        .contains(&k.as_str())),
        "{keys:?}"
    );
    assert_eq!(file["lastCountedCheck"], "2026-12-01");
}

/// The counting source not taking the request leaves the day unremembered: the next check's
/// request says it is the day's first again.
#[tokio::test]
async fn a_check_the_counting_source_did_not_answer_is_not_remembered() {
    let fake = Arc::new(Fake::default());
    fake.count_down.store(true, Ordering::SeqCst);
    let h = harness(Some(fake.clone())).await;
    h.call("check_for_updates", json!({})).await;
    checked(&h, &fake, 1).await;
    fake.count_down.store(false, Ordering::SeqCst);
    h.call("check_for_updates", json!({})).await;
    checked(&h, &fake, 2).await;
    h.call("check_for_updates", json!({})).await;
    checked(&h, &fake, 3).await;
    let counts = fake.counts.lock().unwrap().clone();
    assert!(counts[0].day && counts[1].day, "{counts:?}");
    assert!(!counts[2].day, "{counts:?}");
}

/// Restarting to update waits for git: refused, with the repository named, while an
/// operation runs there.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn restart_is_refused_while_an_operation_runs() {
    let repo = TestRepo::new();
    let head = repo.commit("one");
    let fake = Arc::new(Fake::default());
    *fake.offer.lock().unwrap() = Some("0.4.1".into());
    let h = harness(Some(fake.clone())).await;
    h.call("check_for_updates", json!({})).await;
    h.wait_state("ready").await;

    let snap = h.call("open_repo", json!({"path": repo.path()})).await;
    let id = snap["repoId"].as_u64().unwrap() as u32;
    let m = h.core.manager().unwrap().clone();
    m.set_op_delay(Duration::from_millis(800));
    let op = tokio::spawn({
        let (m, wt) = (m.clone(), repo.path().to_path_buf());
        async move {
            m.run_op(id, in_wt(&wt, create_branch("a", &head)), &[])
                .await
        }
    });
    h.sink
        .wait_for(TIMEOUT, |n, v| {
            n == "repo-changed" && v["repoId"] == id && v["op"].is_object()
        })
        .await
        .expect("running");
    let refused = h.fail("restart_to_update").await;
    assert_eq!(refused.code, ErrorCode::Busy);
    let name = Path::new(repo.path())
        .file_name()
        .unwrap()
        .to_string_lossy();
    assert_eq!(
        refused.message,
        format!("gg cannot restart while git is working in {name}. Restart once it is done.")
    );
    assert_eq!(fake.installs.load(Ordering::SeqCst), 0);
    assert_eq!(h.call("update_status", json!({})).await["state"], "ready");
    op.await.unwrap().expect("op");
    h.call("restart_to_update", json!({})).await;
    assert_eq!(fake.installs.load(Ordering::SeqCst), 1);
}

#[test]
fn the_version_rule_is_exported() {
    assert!(is_newer("0.4.0", "0.4.1"));
    assert!(!is_newer("0.4.1", "0.4.1"));
}

/// From the moment a restart to update is asked for until the install fails, no operation
/// or fetch the user asks for is admitted; refused with a plain message, and admitted again
/// once the install has failed.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn while_restarting_no_operation_is_admitted() {
    let repo = TestRepo::new();
    let head = repo.commit("one");
    let fake = Arc::new(Fake::default());
    *fake.offer.lock().unwrap() = Some("0.4.1".into());
    let (release, gate) = std::sync::mpsc::channel();
    *fake.install_gate.lock().unwrap() = Some(gate);
    let h = harness(Some(fake.clone())).await;
    h.call("check_for_updates", json!({})).await;
    h.wait_state("ready").await;
    let snap = h.call("open_repo", json!({"path": repo.path()})).await;
    let id = snap["repoId"].as_u64().unwrap() as u32;

    let restart = tokio::spawn({
        let core = h.core.clone();
        async move { core.dispatch("restart_to_update", json!({})).await }
    });
    h.wait_state("installing").await;
    let m = h.core.manager().unwrap().clone();
    let refused = m
        .run_op(id, in_wt(repo.path(), create_branch("late", &head)), &[])
        .await
        .unwrap_err();
    assert_eq!(refused.code, ErrorCode::Busy);
    assert_eq!(refused.message, "gg is restarting to update.");
    let fetch = h
        .core
        .dispatch("fetch", json!({"repoId": id}))
        .await
        .unwrap_err();
    assert_eq!(fetch.message, "gg is restarting to update.");
    assert!(m.busy_repo().is_none(), "nothing was let in");

    // The install fails: operations are admitted again.
    release.send(false).unwrap();
    let failed = restart.await.unwrap().unwrap_err();
    assert_eq!(failed.code, ErrorCode::Io);
    m.run_op(id, in_wt(repo.path(), create_branch("later", &head)), &[])
        .await
        .expect("admitted again");
}

/// Two quick changes of the setting: what is in effect is what was saved last, whatever
/// order the calls finish in.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_setting_in_effect_is_the_one_saved_last() {
    let fake = Arc::new(Fake::default());
    let h = harness(Some(fake)).await;
    for round in 0..20 {
        let calls: Vec<_> = [round % 2 == 0, round % 2 == 1]
            .into_iter()
            .map(|on| {
                let core = h.core.clone();
                tokio::spawn(async move {
                    core.dispatch("update_settings", json!({"patch": {"checkForUpdates": on}}))
                        .await
                        .unwrap()
                })
            })
            .collect();
        for call in calls {
            call.await.unwrap();
        }
        let saved = h.call("get_app_state", json!({})).await["settings"]["checkForUpdates"]
            .as_bool()
            .unwrap();
        assert_eq!(h.core.update_checks_on(), saved, "round {round}");
    }
}

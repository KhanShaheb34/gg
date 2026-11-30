//! Diffs coloured off every other thread: each request on a thread of its own (and the pieces
//! of a long file on a few more), never on the threads that serve commands. A request is
//! named by its view (one per repository tab, and the Pull requests page): a newer one for the
//! same view stops the older one at its next line, and the git it runs. The answer waits for
//! the UI under a number (a ticket) it was given with the diff.
//!
//! Nothing can take the app down or hang it from here: a panic stays on its thread (caught at
//! the boundary, the diff stays plain), each colouring has a time budget past which it stops
//! and the diff stays plain, and the UI's wait for it ends a little after that budget whatever
//! happens. A thread that does not end (a definition that never finishes a line) is left
//! behind: past a few such threads, nothing more is coloured this session.

use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::sync::oneshot;

use super::Budget;
use super::job::{Colours, Job, colour};
use crate::git::runner::Stop;

/// How long one diff's colouring may take: past it, the diff stays plain.
const BUDGET: Duration = Duration::from_millis(1500);
/// Colourings running at once at most: one per view, more only while those a newer one
/// replaced notice it.
const MAX_LIVE: usize = 8;

/// A colouring under way: its ticket, the flag that stops it, the git it runs.
struct Running {
    ticket: u64,
    cancel: Arc<AtomicBool>,
    stop: Option<Arc<Stop>>,
}

#[derive(Default)]
struct Registry {
    next: u64,
    answers: HashMap<u64, oneshot::Receiver<Option<Colours>>>,
    views: HashMap<String, Running>,
}

static REGISTRY: Mutex<Option<Registry>> = Mutex::new(None);
static LIVE: AtomicUsize = AtomicUsize::new(0);
/// Colourings started this session (tests: a setting that is off starts none).
static STARTED: AtomicU64 = AtomicU64::new(0);

fn registry<T>(f: impl FnOnce(&mut Registry) -> T) -> T {
    let mut guard = REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(Registry::default))
}

/// How many threads one colouring may use: the cores but one, at most four.
fn threads() -> usize {
    std::thread::available_parallelism()
        .map_or(1, |n| n.get().saturating_sub(1))
        .clamp(1, 4)
}

/// Starts colouring `job` for view `view` (stopping the view's older colouring, and `stop`,
/// the git it runs, with it); the ticket its answer waits under. `None` when nothing could
/// be started (too many colourings left behind).
pub(crate) fn start(view: &str, job: Job, stop: Option<Arc<Stop>>) -> Option<u64> {
    start_within(view, job, stop, BUDGET)
}

/// [`start`], with a time budget of `budget`.
fn start_within(view: &str, job: Job, stop: Option<Arc<Stop>>, budget: Duration) -> Option<u64> {
    let cancel = Arc::new(AtomicBool::new(false));
    let (tx, rx) = oneshot::channel();
    let ticket = registry(|r| {
        if let Some(older) = r.views.remove(view) {
            older.cancel.store(true, Ordering::Relaxed);
            if let Some(s) = older.stop {
                s.stop();
            }
            r.answers.remove(&older.ticket);
        }
        if LIVE.load(Ordering::Relaxed) >= MAX_LIVE {
            return None;
        }
        r.next += 1;
        let ticket = r.next;
        r.answers.insert(ticket, rx);
        r.views.insert(
            view.to_owned(),
            Running {
                ticket,
                cancel: cancel.clone(),
                stop,
            },
        );
        Some(ticket)
    })?;
    STARTED.fetch_add(1, Ordering::Relaxed);
    LIVE.fetch_add(1, Ordering::Relaxed);
    let view = view.to_owned();
    let deadline = Instant::now() + budget;
    let spawned = std::thread::Builder::new()
        .name("gg-highlight".into())
        .spawn(move || {
            let budget = Budget {
                deadline,
                cancel: &cancel,
            };
            let got = catch_unwind(AssertUnwindSafe(|| colour(job, threads(), budget)));
            let _ = tx.send(match got {
                Ok(Ok(colours)) => Some(colours),
                _ => None,
            });
            LIVE.fetch_sub(1, Ordering::Relaxed);
            registry(|r| {
                if r.views.get(&view).is_some_and(|run| run.ticket == ticket) {
                    r.views.remove(&view);
                }
            });
        });
    if spawned.is_err() {
        LIVE.fetch_sub(1, Ordering::Relaxed);
        registry(|r| r.answers.remove(&ticket));
        return None;
    }
    Some(ticket)
}

/// Stops view `view`'s colouring, if one runs (another file is asked for), and drops its
/// answer.
pub(crate) fn cancel(view: &str) {
    registry(|r| {
        if let Some(older) = r.views.remove(view) {
            older.cancel.store(true, Ordering::Relaxed);
            if let Some(s) = older.stop {
                s.stop();
            }
            r.answers.remove(&older.ticket);
        }
    });
}

/// The colours waiting under `ticket`, once they are done: `None` when the diff stays plain
/// (no language, past a cap or the budget, stopped by a newer request, a failure), or when
/// the ticket is not a current one.
pub async fn colours(ticket: u64) -> Option<Colours> {
    let rx = registry(|r| r.answers.remove(&ticket))?;
    match tokio::time::timeout(BUDGET + Duration::from_secs(1), rx).await {
        Ok(Ok(answer)) => answer,
        _ => None,
    }
}

/// Colourings started this session.
pub fn started() -> u64 {
    STARTED.load(Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syntax::job::Side;

    fn job(text: String, read: impl FnOnce() -> Option<Vec<u8>> + Send + 'static) -> Job {
        let n = text.lines().count();
        let patch = format!(
            "@@ -0,0 +1,{n} @@\n{}",
            text.lines().map(|l| format!("+{l}\n")).collect::<String>()
        );
        Job {
            path: "a.ts".into(),
            hunks: crate::git::diff::parse_hunks(&patch),
            old: None,
            new: Some(Side {
                blob: None,
                read: Box::new(read),
            }),
            alone: false,
        }
    }

    /// A panic while colouring stays on its thread: the diff stays plain, and the next
    /// colouring works.
    #[tokio::test]
    async fn a_panic_stays_on_its_thread() {
        let t = start(
            "test-panic",
            job("let a = 1;\n".into(), || panic!("a definition gone wrong")),
            None,
        )
        .unwrap();
        assert!(colours(t).await.is_none());
        let text = "let a = 1;\n".to_owned();
        let bytes = text.clone().into_bytes();
        let t = start("test-panic", job(text, move || Some(bytes)), None).unwrap();
        assert_eq!(colours(t).await.unwrap().len(), 1);
    }

    /// Past its time budget a colouring stops, and the diff stays plain.
    #[tokio::test]
    async fn past_its_budget_it_stays_plain() {
        let text: String = (0..4_000)
            .map(|i| format!("export const v{i} = {{ a: [{i}, \"x\"] }};\n"))
            .collect();
        let bytes = text.clone().into_bytes();
        let started = Instant::now();
        let t = start_within(
            "test-budget",
            job(text, move || Some(bytes)),
            None,
            Duration::from_millis(5),
        )
        .unwrap();
        assert!(colours(t).await.is_none());
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "{:?}",
            started.elapsed()
        );
    }
}

//! Diffs coloured off every other thread. A diff read for a view (one per repository tab, and
//! the Pull requests page) registers its colouring under a number, a ticket, given with the
//! diff; nothing runs yet, so the plain diff goes out as fast as without colours. The UI asks
//! for the ticket's colours once it has painted the lines: then the colouring runs, on a
//! thread of its own (and the pieces of a long file on a few more), never on the threads that
//! serve commands. A newer diff for the same view drops the older one's colouring, or stops it
//! at its next line, and the git it runs. A colouring never asked for never runs.
//!
//! Nothing can take the app down or hang it from here: a panic stays on its thread (caught at
//! the boundary, the diff stays plain; the release build aborts on a panic instead of
//! unwinding, which would make the app a third larger, so there the one panic syntect has, a
//! regular expression that does not compile, is ruled out when the definitions are written
//! and by a test of the ones shipped), each colouring has a time budget past which it stops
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

/// A colouring registered, not asked for yet.
struct Pending {
    job: Job,
    budget: Duration,
}

/// A view's colouring: its ticket, the flag that stops it, the git it runs.
struct Current {
    ticket: u64,
    cancel: Arc<AtomicBool>,
    stop: Option<Arc<Stop>>,
}

#[derive(Default)]
struct Registry {
    next: u64,
    pending: HashMap<u64, (Pending, Arc<AtomicBool>)>,
    views: HashMap<String, Current>,
}

static REGISTRY: Mutex<Option<Registry>> = Mutex::new(None);
static LIVE: AtomicUsize = AtomicUsize::new(0);
/// Colourings run this session (tests: a setting that is off runs none).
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

/// Drops view `view`'s colouring: not run if it was not asked for yet, else stopped (with
/// the git it runs).
fn drop_current(r: &mut Registry, view: &str) {
    if let Some(older) = r.views.remove(view) {
        older.cancel.store(true, Ordering::Relaxed);
        if let Some(s) = older.stop {
            s.stop();
        }
        r.pending.remove(&older.ticket);
    }
}

/// Registers the colouring of `job` for view `view` (dropping the view's older one; `stop`
/// stops the git it runs); the ticket its colours are asked for by.
pub(crate) fn register(view: &str, job: Job, stop: Option<Arc<Stop>>) -> u64 {
    register_within(view, job, stop, BUDGET)
}

/// [`register`], with a time budget of `budget`.
fn register_within(view: &str, job: Job, stop: Option<Arc<Stop>>, budget: Duration) -> u64 {
    let cancel = Arc::new(AtomicBool::new(false));
    registry(|r| {
        drop_current(r, view);
        r.next += 1;
        let ticket = r.next;
        r.pending
            .insert(ticket, (Pending { job, budget }, cancel.clone()));
        r.views.insert(
            view.to_owned(),
            Current {
                ticket,
                cancel,
                stop,
            },
        );
        ticket
    })
}

/// Drops view `view`'s colouring, if it has one (another file is asked for).
pub(crate) fn cancel(view: &str) {
    registry(|r| drop_current(r, view));
}

/// The colours of `ticket`: its colouring runs now, and they come once it is done. `None`
/// when the diff stays plain (no language, past a cap or the budget, dropped for a newer
/// request, a failure), or when the ticket is not a current one (asked for already, never
/// given).
pub async fn colours(ticket: u64) -> Option<Colours> {
    let (pending, cancel) = registry(|r| r.pending.remove(&ticket))?;
    // A slot taken in one step: never more than MAX_LIVE at once.
    if cancel.load(Ordering::Relaxed)
        || LIVE
            .fetch_update(Ordering::AcqRel, Ordering::Relaxed, |n| {
                (n < MAX_LIVE).then_some(n + 1)
            })
            .is_err()
    {
        return None;
    }
    let (tx, rx) = oneshot::channel();
    STARTED.fetch_add(1, Ordering::Relaxed);
    let deadline = Instant::now() + pending.budget;
    let job = pending.job;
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
        });
    if spawned.is_err() {
        LIVE.fetch_sub(1, Ordering::Relaxed);
        return None;
    }
    match tokio::time::timeout(BUDGET + Duration::from_secs(1), rx).await {
        Ok(Ok(answer)) => answer,
        _ => None,
    }
}

/// Colourings run this session.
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
        let t = register(
            "test-panic",
            job("let a = 1;\n".into(), || panic!("a definition gone wrong")),
            None,
        );
        assert!(colours(t).await.is_none());
        let text = "let a = 1;\n".to_owned();
        let bytes = text.clone().into_bytes();
        let t = register("test-panic", job(text, move || Some(bytes)), None);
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
        let t = register_within(
            "test-budget",
            job(text, move || Some(bytes)),
            None,
            Duration::from_millis(5),
        );
        assert!(colours(t).await.is_none());
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "{:?}",
            started.elapsed()
        );
    }
}

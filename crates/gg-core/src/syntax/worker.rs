//! Diffs coloured off every other thread. A diff read for a view (one per repository tab, and
//! the Pull requests page) starts its colouring at once, under a number (a ticket) given with
//! the diff, on a thread of its own at a low priority (and the pieces of a long file on a few
//! more), never on the threads that serve commands, so the plain diff and the UI drawing it
//! come first. Its first rows are ready first (see `job::FIRST_ROWS`), then all of them; the UI
//! asks for each once it has painted the lines. A newer diff for the same view stops the older
//! colouring at its next line, and the git it runs.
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

use tokio::sync::watch;

use super::Budget;
use super::job::{Colours, Job, colour};
use crate::git::runner::Stop;

/// How long one diff's colouring may take: past it, the diff stays plain.
const BUDGET: Duration = Duration::from_millis(1500);
/// The budget a test run set instead, in milliseconds (0: none, [`BUDGET`] it is).
static BUDGET_MS: AtomicU64 = AtomicU64::new(0);
/// Colourings running at once at most: one per view, more only while those a newer one
/// replaced notice it.
const MAX_LIVE: usize = 8;

/// Where a colouring is.
#[derive(Clone)]
enum Stage {
    Working,
    /// Its first rows are coloured (the others plain for now).
    First(Arc<Colours>),
    /// Done: every row, or `None` when the diff stays plain.
    Done(Option<Arc<Colours>>),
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
    answers: HashMap<u64, watch::Receiver<Stage>>,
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

/// Stops view `view`'s colouring (with the git it runs) and drops its answer.
fn drop_current(r: &mut Registry, view: &str) {
    if let Some(older) = r.views.remove(view) {
        older.cancel.store(true, Ordering::Relaxed);
        if let Some(s) = older.stop {
            s.stop();
        }
        r.answers.remove(&older.ticket);
    }
}

/// How long one diff's colouring may take now.
fn budget() -> Duration {
    match BUDGET_MS.load(Ordering::Relaxed) {
        0 => BUDGET,
        ms => Duration::from_millis(ms),
    }
}

/// Sets how long one diff's colouring may take instead of 1.5 s: for the devserver's
/// end-to-end runs only (the `tool-path` feature, never in the app), whose unoptimised build
/// on a busy machine can take longer than that over a small file.
#[cfg(feature = "tool-path")]
pub fn set_budget(budget: Duration) {
    let ms = u64::try_from(budget.as_millis()).unwrap_or(u64::MAX);
    BUDGET_MS.store(ms.max(1), Ordering::Relaxed);
}

/// Starts colouring `job` for view `view` (stopping the view's older one; `stop` stops the git
/// it runs); the ticket its colours are asked for by.
pub(crate) fn register(view: &str, job: Job, stop: Option<Arc<Stop>>) -> u64 {
    register_within(view, job, stop, budget())
}

/// [`register`], with a time budget of `budget`.
fn register_within(view: &str, job: Job, stop: Option<Arc<Stop>>, budget: Duration) -> u64 {
    let cancel = Arc::new(AtomicBool::new(false));
    let (tx, rx) = watch::channel(Stage::Working);
    let ticket = registry(|r| {
        drop_current(r, view);
        r.next += 1;
        let ticket = r.next;
        r.answers.insert(ticket, rx);
        r.views.insert(
            view.to_owned(),
            Current {
                ticket,
                cancel: cancel.clone(),
                stop,
            },
        );
        ticket
    });
    // A slot taken in one step: never more than MAX_LIVE at once.
    if LIVE
        .fetch_update(Ordering::AcqRel, Ordering::Relaxed, |n| {
            (n < MAX_LIVE).then_some(n + 1)
        })
        .is_err()
    {
        let _ = tx.send(Stage::Done(None));
        return ticket;
    }
    STARTED.fetch_add(1, Ordering::Relaxed);
    let deadline = Instant::now() + budget;
    let spawned = std::thread::Builder::new()
        .name("gg-highlight".into())
        .spawn(move || {
            crate::platform::lower_this_thread();
            let budget = Budget {
                deadline,
                cancel: &cancel,
            };
            let got = catch_unwind(AssertUnwindSafe(|| {
                colour(job, threads(), budget, &mut |first| {
                    let _ = tx.send(Stage::First(Arc::new(first)));
                })
            }));
            let _ = tx.send(Stage::Done(match got {
                Ok(Ok(colours)) => Some(Arc::new(colours)),
                _ => None,
            }));
            LIVE.fetch_sub(1, Ordering::Relaxed);
        });
    if spawned.is_err() {
        LIVE.fetch_sub(1, Ordering::Relaxed);
    }
    ticket
}

/// Stops view `view`'s colouring, if one runs (another file is asked for), and drops its
/// answer.
pub(crate) fn cancel(view: &str) {
    registry(|r| drop_current(r, view));
}

/// The colours of `ticket` once they are ready: with `first`, as soon as its first rows are
/// (the rest plain for now), else once every row is; and whether they are every row's. `None`
/// when the diff stays plain (no language, past a cap or the budget, stopped by a newer
/// request, a failure), or when the ticket is not a current one.
pub async fn colours(ticket: u64, first: bool) -> Option<(Arc<Colours>, bool)> {
    let mut rx = registry(|r| r.answers.get(&ticket).cloned())?;
    let ready = |s: &Stage| matches!(s, Stage::Done(_)) || (first && matches!(s, Stage::First(_)));
    let stage =
        match tokio::time::timeout(budget() + Duration::from_secs(1), rx.wait_for(ready)).await {
            Ok(Ok(s)) => s.clone(),
            _ => Stage::Done(None),
        };
    match stage {
        Stage::First(c) => Some((c, false)),
        Stage::Done(c) => {
            registry(|r| r.answers.remove(&ticket));
            c.map(|c| (c, true))
        }
        Stage::Working => None,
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
        assert!(colours(t, false).await.is_none());
        let text = "let a = 1;\n".to_owned();
        let bytes = text.clone().into_bytes();
        let t = register("test-panic", job(text, move || Some(bytes)), None);
        assert_eq!(colours(t, false).await.unwrap().0.len(), 1);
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
        assert!(colours(t, false).await.is_none());
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "{:?}",
            started.elapsed()
        );
    }
}

//! One diff's colours: its language, each side's content (only when it is not coloured
//! already), each side coloured whole from its first line, then each of the diff's lines given
//! its side's tokens: an added or context line the new file's, a removed line the old file's.
//! A line whose text is not the file's line by its number (the file changed since the diff was
//! read) stays plain. A pull request's file has no content: each hunk is coloured on its own,
//! from its first line.

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex};

use syntect::parsing::SyntaxReference;

use super::cache::{self, Content};
use super::engine::{self, Align, Run, colour_file, colour_old};
use super::{Budget, MAX_FILE_LINES, Stopped, detect, lines_of, within_caps};
use crate::dto::{DiffHunk, DiffLineKind};

/// Reads a side's content (`None`: it could not be read, or it is past the caps).
pub(crate) type Read = Box<dyn FnOnce() -> Option<Vec<u8>> + Send>;

/// One side of a diff: its blob's id when it is one (then a side coloured before is not read
/// again), and how to read it.
pub(crate) struct Side {
    pub blob: Option<String>,
    pub read: Read,
}

/// What to colour.
pub(crate) struct Job {
    /// The file's path (its language by its name).
    pub path: String,
    pub hunks: Vec<DiffHunk>,
    /// Its sides: none for a pull request's file (its hunks are coloured alone).
    pub old: Option<Side>,
    pub new: Option<Side>,
    /// A pull request's file.
    pub alone: bool,
}

/// Each of the diff's lines' tokens, hunk by hunk ("" for a plain one, a note).
pub type Colours = Vec<String>;

/// A side as read: its lines (`None` past the caps), and what it is in the cache.
#[derive(Clone)]
struct Text {
    content: Content,
    lines: Option<Vec<String>>,
}

/// A side read at most once, whoever asks first (the first rows' colouring, then the rest).
struct Shared {
    blob: Option<String>,
    read: std::sync::Mutex<Option<Read>>,
    text: std::sync::OnceLock<Option<Text>>,
}

/// A side not read yet (read once, shared), or read already.
#[derive(Clone)]
enum Either {
    Side(Arc<Shared>),
    Read(Option<Text>),
}

impl Either {
    fn of(side: Side) -> Self {
        Either::Side(Arc::new(Shared {
            blob: side.blob,
            read: std::sync::Mutex::new(Some(side.read)),
            text: std::sync::OnceLock::new(),
        }))
    }

    /// Its blob's id, when it is one.
    fn blob(&self) -> Option<Content> {
        match self {
            Either::Side(s) => s.blob.clone().map(Content::Blob),
            Either::Read(_) => None,
        }
    }

    /// Read now if it was not.
    fn read(self) -> Option<Text> {
        match self {
            Either::Side(shared) => shared
                .text
                .get_or_init(|| {
                    let read = shared.read.lock().ok()?.take()?;
                    let bytes = read()?;
                    let content = match &shared.blob {
                        Some(id) => Content::Blob(id.clone()),
                        None => Content::of_bytes(&bytes),
                    };
                    Some(Text {
                        content,
                        lines: lines_of(&bytes),
                    })
                })
                .clone(),
            Either::Read(t) => t,
        }
    }
}

/// How many of a diff's first lines are coloured first, on their own (about what a view shows
/// when a file opens), when it has more.
pub(crate) const FIRST_ROWS: usize = 80;

/// The colours of `job` (see the module comment), within `budget`, on up to `threads`. A diff
/// of more than [`FIRST_ROWS`] lines has its first ones coloured first and handed to `on_first`
/// (they need the file only down to them), then all of them.
pub(crate) fn colour(
    job: Job,
    threads: usize,
    budget: Budget<'_>,
    on_first: &mut dyn FnMut(Colours),
) -> Result<Colours, Stopped> {
    if job.alone {
        return colour_alone(&job.path, &job.hunks, budget);
    }
    let Job {
        path,
        hunks,
        old,
        new,
        ..
    } = job;
    let (old, new) = (old.map(Either::of), new.map(Either::of));
    if let Some(syntax) = detect(&path, None) {
        return colour_staged(syntax, &hunks, old, new, threads, budget, on_first);
    }
    // A script without an extension: its first line (#!) may say. The new side is read for
    // it, else the old.
    let name = path.rsplit('/').next().unwrap_or(&path);
    if name.trim_start_matches('.').contains('.') {
        return Err(Stopped::Plain);
    }
    let (old, new) = match new {
        Some(n) => (old, Some(Either::Read(n.read()))),
        None => (old.map(|o| Either::Read(o.read())), None),
    };
    let first = match (&new, &old) {
        (Some(Either::Read(Some(t))), _) | (None, Some(Either::Read(Some(t)))) => {
            t.lines.as_ref().and_then(|l| l.first().cloned())
        }
        _ => None,
    };
    let syntax = first
        .and_then(|f| detect(&path, Some(&f)))
        .ok_or(Stopped::Plain)?;
    colour_staged(syntax, &hunks, old, new, threads, budget, on_first)
}

/// `hunks`' first [`FIRST_ROWS`] lines coloured and handed to `first` (when there are more),
/// then all of them. Each side is read once for both.
#[allow(clippy::too_many_arguments)]
fn colour_staged(
    syntax: &'static SyntaxReference,
    hunks: &[DiffHunk],
    old: Option<Either>,
    new: Option<Either>,
    threads: usize,
    budget: Budget<'_>,
    first: &mut dyn FnMut(Colours),
) -> Result<Colours, Stopped> {
    let rows: usize = hunks.iter().map(|h| h.lines.len()).sum();
    if rows > FIRST_ROWS {
        let mut left = FIRST_ROWS;
        let head: Vec<DiffHunk> = hunks
            .iter()
            .map_while(|h| {
                (left > 0).then(|| {
                    let mut h = h.clone();
                    h.lines.truncate(left);
                    left -= h.lines.len();
                    h
                })
            })
            .collect();
        match colour_known(syntax, &head, old.clone(), new.clone(), threads, budget) {
            Ok(c) => first(c),
            Err(Stopped::Cancelled) => return Err(Stopped::Cancelled),
            Err(_) => {}
        }
    }
    colour_known(syntax, hunks, old, new, threads, budget)
}

/// Lines by number (from 1) of `lines` that are of `kind`, on `side`'s numbers.
fn needed(hunks: &[DiffHunk], old: bool) -> BTreeSet<usize> {
    hunks
        .iter()
        .flat_map(|h| &h.lines)
        .filter_map(|l| match (l.kind, old) {
            (DiffLineKind::Del, true) => l.old,
            (DiffLineKind::Add | DiffLineKind::Context, false) => l.new,
            _ => None,
        })
        .map(|n| n as usize)
        .collect()
}

/// What each old line up to `upto` is to the new file, from the hunks (lines between them
/// are the same lines, moved by what the hunks before added and removed).
pub(crate) fn align_of(hunks: &[DiffHunk], upto: usize) -> Vec<Align> {
    let mut out: Vec<Align> = Vec::with_capacity(upto);
    let mut delta: isize = 0;
    let fill = |out: &mut Vec<Align>, to: usize, delta: isize| {
        while out.len() + 1 < to && out.len() < upto {
            let l = out.len() + 1;
            let m = l as isize + delta;
            out.push(if m >= 1 {
                Align::Same(m as usize)
            } else {
                Align::Removed
            });
        }
    };
    for line in hunks.iter().flat_map(|h| &h.lines) {
        match (line.kind, line.old, line.new) {
            (DiffLineKind::Context, Some(o), Some(n)) => {
                let o = o as usize;
                fill(&mut out, o, delta);
                if out.len() + 1 == o && out.len() < upto {
                    out.push(Align::Same(n as usize));
                }
                delta = n as isize - o as isize;
            }
            (DiffLineKind::Del, Some(o), _) => {
                let o = o as usize;
                fill(&mut out, o, delta);
                if out.len() + 1 == o && out.len() < upto {
                    out.push(Align::Removed);
                }
                delta -= 1;
            }
            (DiffLineKind::Add, _, Some(_)) => delta += 1,
            _ => {}
        }
        if out.len() >= upto {
            break;
        }
    }
    fill(&mut out, upto + 1, delta);
    out
}

/// The new line each old line of `align` up to the last needed is the same as, at most: how
/// far the new side must be coloured for the old one to use it.
fn new_reach(align: &[Align]) -> usize {
    align
        .iter()
        .filter_map(|a| match a {
            Align::Same(m) => Some(*m),
            Align::Removed => None,
        })
        .max()
        .unwrap_or(0)
}

/// Whether `hit` has every line of `need` coloured.
fn has_all(hit: &cache::Lines, need: &BTreeSet<usize>) -> bool {
    need.iter()
        .all(|&n| hit.get(n - 1).is_some_and(Option::is_some))
}

/// The cached lines of `side` when they hold every line of `need`: a blob by its id, without
/// reading it; content from the disk is read (it is known by its hash), and kept read.
fn cached(
    side: &mut Option<Either>,
    name: &'static str,
    need: &BTreeSet<usize>,
) -> Option<Arc<cache::Lines>> {
    let content = match side.as_ref()? {
        Either::Side(s) if s.blob.is_some() => side.as_ref()?.blob()?,
        Either::Side(_) => {
            let text = side.take()?.read();
            let content = text.as_ref().map(|t| t.content.clone());
            *side = Some(Either::Read(text));
            content?
        }
        Either::Read(text) => text.as_ref()?.content.clone(),
    };
    cache::with(|c| c.get(&content, name)).filter(|hit| has_all(hit, need))
}

fn colour_known(
    syntax: &'static SyntaxReference,
    hunks: &[DiffHunk],
    mut old: Option<Either>,
    mut new: Option<Either>,
    threads: usize,
    budget: Budget<'_>,
) -> Result<Colours, Stopped> {
    let name: &'static str = &syntax.name;
    let mut need_new = needed(hunks, false);
    let mut need_old = needed(hunks, true);
    // A side whose lines go past the cap is a file past it: plain, and nothing is prepared for
    // it (its numbers could be anything).
    if need_new.last().is_some_and(|&n| n > MAX_FILE_LINES) {
        need_new.clear();
        new = None;
    }
    if need_old.last().is_some_and(|&n| n > MAX_FILE_LINES) {
        need_old.clear();
        old = None;
    }
    let last_old = need_old.last().copied().unwrap_or(0);
    // Mostly removed lines: the old side is coloured on its own, in pieces, beside the new
    // side, rather than line by line leaning on it.
    let apart = need_old.len() * 2 > last_old;
    let align = if apart {
        Vec::new()
    } else {
        align_of(hunks, last_old)
    };

    // Each side from the cache when it has every line needed; content read from the disk is
    // kept read, to check the diff's lines against.
    let mut new_lines: Option<Vec<String>> = None;
    let mut new_tokens = cached(&mut new, name, &need_new);
    if new_tokens.is_some()
        && let Some(Either::Read(Some(text))) = &new
    {
        new_lines = text.lines.clone();
    }
    let old_tokens = if need_old.is_empty() {
        None
    } else {
        cached(&mut old, name, &need_old)
    };
    let old_wanted = !need_old.is_empty() && old_tokens.is_none() && old.is_some();
    let lean = old_wanted && !apart;
    // The old side is read meanwhile (git, a few ms), on a thread of its own.
    let old_read = if old_wanted {
        old.map(OldRead::start)
    } else {
        None
    };

    // Coloured apart: on its own threads, beside the new side. Held where the thread takes it
    // from, so that without a thread to be had it is coloured here instead.
    let (old_apart, old_read) = if apart {
        (old_read, None)
    } else {
        (None, old_read)
    };
    let apart_slot = Mutex::new(old_apart);

    std::thread::scope(|scope| -> Result<Colours, Stopped> {
        let need_old = &need_old;
        let slot = &apart_slot;
        let apart_alone = move || -> Result<Option<OldDone>, Stopped> {
            let reading = slot.lock().ok().and_then(|mut s| s.take());
            colour_apart(reading, syntax, need_old, last_old, threads, budget)
        };
        // With no thread to be had, it is coloured here, after the new side.
        let old_apart = if slot.lock().is_ok_and(|s| s.is_some()) {
            engine::spawn_scoped(scope, "gg-syntax-old", apart_alone).ok()
        } else {
            None
        };

        // The new side is coloured when it is not in the cache, or when the old side leans on it.
        let mut new_run: Option<Run> = None;
        if (new_tokens.is_none() || lean)
            && let Some(text) = new.and_then(Either::read)
            && let Some(lines) = text.lines
        {
            let upto = need_new
                .last()
                .copied()
                .unwrap_or(0)
                .max(if lean { new_reach(&align) } else { 0 })
                .min(lines.len());
            let run = colour_file(syntax, &lines, upto, threads, budget)?;
            let kept: cache::Lines = run.tokens.iter().cloned().map(Some).collect();
            cache::with(|c| c.put(text.content, name, kept.clone()));
            new_tokens = Some(Arc::new(kept));
            new_run = Some(run);
            new_lines = Some(lines);
        }

        // The old side: its removed lines, leaning on the new side's work, or coloured apart.
        let mut done: Option<OldDone> = match old_apart {
            Some(h) => h.join().unwrap_or(Err(Stopped::Plain))?,
            None => apart_alone()?,
        };
        if let Some(text) = old_read.and_then(OldRead::finish)
            && let Some(lines) = text.lines
        {
            let found = match (&new_run, &new_lines) {
                (Some(run), Some(new)) => {
                    colour_old(syntax, &lines, &align, new, run, need_old, budget)?
                }
                _ => {
                    // No new side to lean on (a deleted file): the old side on its own.
                    let run = colour_file(syntax, &lines, last_old, threads, budget)?;
                    need_old
                        .iter()
                        .filter_map(|&n| run.tokens.get(n - 1).map(|t| (n, t.clone())))
                        .collect()
                }
            };
            done = Some(OldDone {
                content: text.content,
                lines,
                found,
            });
        }
        let mut old_lines: Option<Vec<String>> = None;
        let mut old_found: Option<HashMap<usize, Box<str>>> = None;
        if let Some(d) = done {
            let mut kept: cache::Lines = vec![None; last_old.min(d.lines.len())];
            for (&n, t) in &d.found {
                if let Some(slot) = kept.get_mut(n - 1) {
                    *slot = Some(t.clone());
                }
            }
            cache::with(|c| c.put(d.content, name, kept));
            old_found = Some(d.found);
            old_lines = Some(d.lines);
        }
        Ok(lay(
            hunks,
            new_lines.as_deref(),
            new_tokens.as_deref(),
            old_lines.as_deref(),
            old_tokens.as_deref(),
            old_found.as_ref(),
        ))
    })
}

/// The old side coloured apart (whole, in pieces, not leaning on the new side): its lines
/// `need_old` once `reading` is read.
fn colour_apart(
    reading: Option<OldRead>,
    syntax: &SyntaxReference,
    need_old: &BTreeSet<usize>,
    last_old: usize,
    threads: usize,
    budget: Budget<'_>,
) -> Result<Option<OldDone>, Stopped> {
    let Some(text) = reading.and_then(OldRead::finish) else {
        return Ok(None);
    };
    let Some(lines) = text.lines else {
        return Ok(None);
    };
    let run = colour_file(syntax, &lines, last_old, threads, budget)?;
    let found = need_old
        .iter()
        .filter_map(|&n| run.tokens.get(n - 1).map(|t| (n, t.clone())))
        .collect();
    Ok(Some(OldDone {
        content: text.content,
        lines,
        found,
    }))
}

/// The old side, coloured: its content, its lines, the tokens of the lines needed.
struct OldDone {
    content: Content,
    lines: Vec<String>,
    found: HashMap<usize, Box<str>>,
}

/// Each diff line its side's tokens, when its text is the file's line as read (when it was
/// read: a side from the cache by its blob id is that blob).
fn lay(
    hunks: &[DiffHunk],
    new_lines: Option<&[String]>,
    new_tokens: Option<&cache::Lines>,
    old_lines: Option<&[String]>,
    old_tokens: Option<&cache::Lines>,
    old_found: Option<&HashMap<usize, Box<str>>>,
) -> Colours {
    let token_of = |tokens: Option<&cache::Lines>, n: usize| -> Option<String> {
        tokens
            .and_then(|t| t.get(n - 1).cloned().flatten())
            .map(String::from)
    };
    let mut out = Vec::new();
    for line in hunks.iter().flat_map(|h| &h.lines) {
        let tokens = match (line.kind, line.old, line.new) {
            (DiffLineKind::Add | DiffLineKind::Context, _, Some(n)) => {
                let n = n as usize;
                let same = new_lines.is_none_or(|l| l.get(n - 1).is_some_and(|t| *t == line.text));
                if same { token_of(new_tokens, n) } else { None }
            }
            (DiffLineKind::Del, Some(o), _) => {
                let o = o as usize;
                let same = old_lines.is_none_or(|l| l.get(o - 1).is_some_and(|t| *t == line.text));
                if !same {
                    None
                } else if let Some(found) = old_found {
                    found.get(&o).map(|t| String::from(&**t))
                } else {
                    token_of(old_tokens, o)
                }
            }
            _ => None,
        };
        out.push(tokens.unwrap_or_default());
    }
    out
}

/// A pull request's file: each hunk coloured on its own from its first line (its old lines,
/// the context and removed ones, and its new lines, the context and added ones), as if it
/// were a file of its own. A hunk that starts inside a comment or a string is coloured wrong
/// at its top: GitHub gives nothing above it.
fn colour_alone(path: &str, hunks: &[DiffHunk], budget: Budget<'_>) -> Result<Colours, Stopped> {
    // GitHub's lines, of any length and number: the same caps as a file's, over all of them.
    if !within_caps(hunks.iter().flat_map(|h| &h.lines).map(|l| l.text.as_str())) {
        return Err(Stopped::Plain);
    }
    let syntax = detect(path, None).ok_or(Stopped::Plain)?;
    let mut out = Vec::new();
    for h in hunks {
        // The hunk with its own numbers, from 1 on each side.
        let mut local = h.clone();
        let (mut o, mut n) = (0u32, 0u32);
        let mut old_lines = Vec::new();
        let mut new_lines = Vec::new();
        for l in &mut local.lines {
            match l.kind {
                DiffLineKind::Context => {
                    o += 1;
                    n += 1;
                    l.old = Some(o);
                    l.new = Some(n);
                    old_lines.push(l.text.clone());
                    new_lines.push(l.text.clone());
                }
                DiffLineKind::Del => {
                    o += 1;
                    l.old = Some(o);
                    l.new = None;
                    old_lines.push(l.text.clone());
                }
                DiffLineKind::Add => {
                    n += 1;
                    l.old = None;
                    l.new = Some(n);
                    new_lines.push(l.text.clone());
                }
                DiffLineKind::Note => {}
            }
        }
        local.old_start = 1;
        local.new_start = 1;
        let hunks = [local];
        let need_old = needed(&hunks, true);
        let align = align_of(&hunks, need_old.last().copied().unwrap_or(0));
        let run = colour_file(syntax, &new_lines, new_lines.len(), 1, budget)?;
        let old = colour_old(
            syntax, &old_lines, &align, &new_lines, &run, &need_old, budget,
        )?;
        for l in &hunks[0].lines {
            let t = match (l.kind, l.old, l.new) {
                (DiffLineKind::Add | DiffLineKind::Context, _, Some(n)) => {
                    run.tokens.get(n as usize - 1).map(|t| String::from(&**t))
                }
                (DiffLineKind::Del, Some(o), _) => {
                    old.get(&(o as usize)).map(|t| String::from(&**t))
                }
                _ => None,
            };
            out.push(t.unwrap_or_default());
        }
    }
    Ok(out)
}

/// A side being read on a thread of its own (or, without one to be had, read when asked).
enum OldRead {
    Reading(std::thread::JoinHandle<Option<Text>>),
    Later(Box<Either>),
}

impl OldRead {
    fn start(side: Either) -> Self {
        if !engine::threads_to_be_had() {
            return Self::Later(Box::new(side));
        }
        let theirs = side.clone();
        match std::thread::Builder::new()
            .name("gg-syntax-read".into())
            .spawn(move || theirs.read())
        {
            Ok(h) => Self::Reading(h),
            Err(_) => Self::Later(Box::new(side)),
        }
    }

    fn finish(self) -> Option<Text> {
        match self {
            Self::Reading(h) => h.join().ok().flatten(),
            Self::Later(side) => side.read(),
        }
    }
}

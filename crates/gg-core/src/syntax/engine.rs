//! Colouring a file's lines: from its first line on (what came before a line decides what it
//! is), on several threads when the file is long, and the old side of a diff mostly from the
//! new side's work.
//!
//! **Several threads.** A long file is cut into pieces at lines that likely start at the top
//! level (no indentation), and each piece but the first is coloured on its own thread as if it
//! started there. Then, in order, each piece's guess is checked: the parser's state where the
//! piece before it ended must be the state the piece was started in. Where it is not (the cut
//! fell inside a block or a comment), the piece is coloured again from the right state, line by
//! line, until its state is the guess's at the same line: from there on the two are the same
//! (the parser is deterministic), and the guess is taken. So the result is always exactly what
//! colouring the file line by line from the top gives; a guess that was wrong costs only time.
//!
//! **The old side.** Where the old file has the new file's lines (outside the hunks, and a
//! hunk's context lines), the old side's state is the new side's whenever the two met in the
//! same state: the lines between are then skipped. Only removed lines, and lines after them
//! until the two states meet again, are coloured.

use std::collections::BTreeSet;
use std::collections::HashMap;

use syntect::parsing::{ParseState, ScopeStack, ScopeStackOp, SyntaxReference};

use super::classes::{Class, Classifier};
use super::{Budget, MAX_LINE_BYTES, Stopped, set, within_caps};

/// Lines below this many are coloured on one thread.
const PARALLEL_MIN_LINES: usize = 96;

#[cfg(test)]
thread_local! {
    /// In a test: no thread is to be had for the colouring started on this thread.
    pub(super) static NO_THREADS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether a thread may be asked of the system (always, but in a test that refuses them).
pub(super) fn threads_to_be_had() -> bool {
    #[cfg(test)]
    if NO_THREADS.with(std::cell::Cell::get) {
        return false;
    }
    true
}

/// Starts `f` on a scoped thread named `name`, at a low priority; an error, never a panic,
/// when the system has no thread to give (the release build aborts on a panic), so the caller
/// can do the work itself.
pub(super) fn spawn_scoped<'scope, 'env, T: Send + 'scope>(
    scope: &'scope std::thread::Scope<'scope, 'env>,
    name: &str,
    f: impl FnOnce() -> T + Send + 'scope,
) -> std::io::Result<std::thread::ScopedJoinHandle<'scope, T>> {
    if !threads_to_be_had() {
        return Err(std::io::Error::other("no thread to be had"));
    }
    std::thread::Builder::new()
        .name(name.into())
        .spawn_scoped(scope, move || {
            crate::platform::lower_this_thread();
            f()
        })
}
/// The fewest lines a piece is given.
const PIECE_MIN_LINES: usize = 48;

/// Where the parser is: its contexts, and the scopes open (for the classes).
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct State {
    parse: ParseState,
    scopes: ScopeStack,
}

impl State {
    /// Before a file's first line.
    pub(crate) fn fresh(syntax: &SyntaxReference) -> Self {
        Self {
            parse: ParseState::new(syntax),
            scopes: ScopeStack::new(),
        }
    }

    /// At the top level of a file, past its first line: the guess a piece starts from.
    fn top(syntax: &SyntaxReference) -> Self {
        let mut s = Self::fresh(syntax);
        let mut c = Classifier::default();
        let _ = s.step("", &mut String::new(), &mut c);
        s
    }

    /// Colours `line` (without its newline) from this state, which moves past it.
    fn step(
        &mut self,
        line: &str,
        buf: &mut String,
        classifier: &mut Classifier,
    ) -> Result<Box<str>, Stopped> {
        if line.len() > MAX_LINE_BYTES {
            return Err(Stopped::Plain);
        }
        buf.clear();
        buf.push_str(line);
        buf.push('\n');
        let ops = self
            .parse
            .parse_line(buf, set())
            .map_err(|_| Stopped::Plain)?;
        Ok(encode(line, &ops, &mut self.scopes, classifier).into_boxed_str())
    }
}

/// Lines coloured, from a file's first: each one's tokens, and the state before each line
/// (`states[i]` before line `i + 1`; one more, after the last).
#[derive(Debug, Default)]
pub(crate) struct Run {
    pub tokens: Vec<Box<str>>,
    pub states: Vec<State>,
}

/// Lines `from..to` (indices into `lines`) coloured from `start`; their states kept.
fn run(
    lines: &[String],
    from: usize,
    to: usize,
    start: State,
    budget: Budget<'_>,
) -> Result<Run, Stopped> {
    let mut c = Classifier::default();
    let mut buf = String::new();
    let mut state = start;
    let mut out = Run {
        tokens: Vec::with_capacity(to - from),
        states: Vec::with_capacity(to - from + 1),
    };
    for (k, line) in lines[from..to].iter().enumerate() {
        if k.is_multiple_of(8) {
            budget.check()?;
        }
        out.states.push(state.clone());
        out.tokens.push(state.step(line, &mut buf, &mut c)?);
    }
    // Past the budget on its last lines too: stopped, not answered.
    budget.check()?;
    out.states.push(state);
    Ok(out)
}

/// Whether `line` likely starts at the file's top level: indented no more than the file's
/// least (`base` bytes), not closing a block, not the middle of a block comment.
fn starts_at_top(line: &str, base: usize) -> bool {
    let bytes = line.as_bytes();
    bytes[..base.min(bytes.len())]
        .iter()
        .all(u8::is_ascii_whitespace)
        && bytes
            .get(base)
            .is_some_and(|b| !b.is_ascii_whitespace() && !matches!(b, b'}' | b')' | b']' | b'*'))
}

/// The least indentation of `lines`' lines that are not blank (bytes).
fn least_indent(lines: &[String]) -> usize {
    lines
        .iter()
        .filter_map(|l| l.bytes().position(|b| !b.is_ascii_whitespace()))
        .min()
        .unwrap_or(0)
}

/// Where the pieces of lines `0..upto` start (the first at 0), about `pieces` of them.
fn cuts(lines: &[String], upto: usize, pieces: usize) -> Vec<usize> {
    let mut out = vec![0];
    let size = upto / pieces;
    let reach = size / 3;
    let base = least_indent(&lines[..upto]);
    for k in 1..pieces {
        let aim = k * size;
        let found = (0..=reach).find_map(|d| {
            [aim + d, aim.saturating_sub(d)]
                .into_iter()
                .find(|&i| i < upto && starts_at_top(&lines[i], base))
        });
        if let Some(i) = found
            && i > *out.last().unwrap_or(&0) + PIECE_MIN_LINES / 2
        {
            out.push(i);
        }
    }
    out
}

/// Lines `0..upto` of `lines` coloured from the file's first, on up to `threads` threads
/// (see the module comment); the same result as one thread's.
pub(crate) fn colour_file(
    syntax: &SyntaxReference,
    lines: &[String],
    upto: usize,
    threads: usize,
    budget: Budget<'_>,
) -> Result<Run, Stopped> {
    if !within_caps(lines.iter().map(String::as_str)) {
        return Err(Stopped::Plain);
    }
    let upto = upto.min(lines.len());
    let pieces = threads.min(upto / PIECE_MIN_LINES).max(1);
    if upto < PARALLEL_MIN_LINES || pieces < 2 {
        return run(lines, 0, upto, State::fresh(syntax), budget);
    }
    let starts = cuts(lines, upto, pieces);
    let ends: Vec<usize> = starts.iter().skip(1).copied().chain([upto]).collect();
    let top = State::top(syntax);
    let mut guesses: Vec<Result<Run, Stopped>> = Vec::new();
    std::thread::scope(|scope| {
        let handles: Vec<_> = starts
            .iter()
            .zip(&ends)
            .skip(1)
            .map(|(&from, &to)| {
                let top = top.clone();
                spawn_scoped(scope, "gg-syntax", move || {
                    run(lines, from, to, top, budget)
                })
            })
            .collect();
        let first = run(lines, 0, ends[0], State::fresh(syntax), budget);
        guesses.push(first);
        for h in handles {
            guesses.push(match h {
                Ok(h) => h.join().unwrap_or(Err(Stopped::Plain)),
                // No thread to be had: this piece is coloured when checked.
                Err(_) => Ok(Run::default()),
            });
        }
    });
    let mut guesses = guesses.into_iter();
    let mut out = guesses.next().unwrap_or(Err(Stopped::Plain))?;
    let mut c = Classifier::default();
    let mut buf = String::new();
    for ((&from, &to), guess) in starts.iter().zip(&ends).skip(1).zip(guesses) {
        // A guess that failed (stopped, over its budget) is coloured here, as one that was
        // wrong from its first line.
        let guess = match guess {
            Ok(g) => g,
            Err(Stopped::Cancelled) => return Err(Stopped::Cancelled),
            Err(_) => Run::default(),
        };
        let mut state = out.states.pop().unwrap_or_else(|| State::fresh(syntax));
        let mut i = from;
        while i < to {
            let k = i - from;
            if guess.states.get(k) == Some(&state) {
                // From here on the guess is what this state gives.
                out.tokens.extend(guess.tokens.into_iter().skip(k));
                out.states.extend(guess.states.into_iter().skip(k));
                state = out.states.pop().unwrap_or_else(|| State::fresh(syntax));
                break;
            }
            if k.is_multiple_of(8) {
                budget.check()?;
            }
            out.states.push(state.clone());
            out.tokens.push(state.step(&lines[i], &mut buf, &mut c)?);
            i += 1;
        }
        out.states.push(state);
    }
    Ok(out)
}

/// What an old line is to the new file: removed, or the same as new line `n` (from 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Align {
    Removed,
    Same(usize),
}

/// The old file's tokens for lines `need` (from 1): its removed lines coloured, and where it
/// has the new file's lines (`align`, for old lines from 1) its state taken from `new_run`'s
/// (of `new`'s lines) once the two meet (see the module comment); only across lines whose text
/// is the same in both as read (a file that changed since its diff was read is not trusted
/// to match it).
pub(crate) fn colour_old(
    syntax: &SyntaxReference,
    old: &[String],
    align: &[Align],
    new: &[String],
    new_run: &Run,
    need: &BTreeSet<usize>,
    budget: Budget<'_>,
) -> Result<HashMap<usize, Box<str>>, Stopped> {
    if !within_caps(old.iter().map(String::as_str)) {
        return Err(Stopped::Plain);
    }
    let mut out = HashMap::new();
    let Some(&last) = need.last() else {
        return Ok(out);
    };
    let last = last.min(old.len()).min(align.len());
    let mut c = Classifier::default();
    let mut buf = String::new();
    let mut state = State::fresh(syntax);
    let mut l = 1;
    let mut count = 0usize;
    while l <= last {
        count += 1;
        if count.is_multiple_of(8) {
            budget.check()?;
        }
        let same = |l: usize, m: usize| new.get(m - 1).is_some_and(|t| *t == old[l - 1]);
        if let Align::Same(m) = align[l - 1]
            && same(l, m)
            && new_run.states.get(m - 1) == Some(&state)
        {
            // The same as the new file from here: past every line that stays the same.
            let (mut l2, mut m2) = (l, m);
            while l2 < last
                && align[l2] == Align::Same(m2 + 1)
                && m2 + 1 < new_run.states.len()
                && same(l2 + 1, m2 + 1)
            {
                l2 += 1;
                m2 += 1;
            }
            if let Some(after) = new_run.states.get(m2) {
                state = after.clone();
                l = l2 + 1;
                continue;
            }
        }
        let tokens = state.step(&old[l - 1], &mut buf, &mut c)?;
        if need.contains(&l) {
            out.insert(l, tokens);
        }
        l += 1;
    }
    Ok(out)
}

/// `line`'s tokens on the wire (see `syntax`'s module comment) from the parser's `ops` (byte
/// offsets into `line` and a LF after it), `stack` the scopes open before it (left as they are
/// after it).
fn encode(
    line: &str,
    ops: &[(usize, ScopeStackOp)],
    stack: &mut ScopeStack,
    classifier: &mut Classifier,
) -> String {
    let mut pieces: Vec<(Class, usize)> = Vec::new();
    let mut push = |class: Class, text: &str| {
        let n: usize = text.chars().map(char::len_utf16).sum();
        if n == 0 {
            return;
        }
        match pieces.last_mut() {
            Some((c, len)) if *c == class => *len += n,
            _ => pieces.push((class, n)),
        }
    };
    let mut at = 0;
    for (pos, op) in ops {
        let pos = (*pos).min(line.len());
        if pos > at && line.is_char_boundary(pos) {
            push(classifier.class_of(stack.as_slice()), &line[at..pos]);
            at = pos;
        }
        let _ = stack.apply(op);
    }
    if at < line.len() {
        push(classifier.class_of(stack.as_slice()), &line[at..]);
    }
    if pieces.iter().all(|(c, _)| *c == Class::Plain) {
        return String::new();
    }
    let mut out = String::with_capacity(pieces.len() * 3);
    for (class, len) in pieces {
        out.push(class.letter());
        out.push_str(&len.to_string());
    }
    out
}

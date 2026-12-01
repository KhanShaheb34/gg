//! `file_diff`: one file's diff for the diff view, read-only. A worktree's file against its
//! HEAD (the Commit tab), or one commit against another (a commit's file against its first
//! parent, Committed on branch from where the branch left its base); and `patch_diff`, a pull
//! request's file from the lines GitHub gave for it.
//!
//! Never a write: git runs with `GIT_OPTIONAL_LOCKS=0` (the runner's), so it does not refresh
//! the index either, and with every clean and smudge filter turned off for the working tree's
//! files (a filter such as Git LFS's would write into the repository). An untracked file is
//! read from the disk by gg itself, inside the worktree only (a link is read as a link, never
//! followed). Each request names its view (the UI's name, one per repository tab): a newer
//! request for the same view stops the older one's git at once.

use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use crate::dto::{DiffBody, DiffSource, EntryStatus, FileDiff, RepoSnapshot};
use crate::error::{CoreError, ErrorCode, Result};
use crate::git::diff::{
    Cap, DIFF_OPTIONS, check_relative, is_object_name, parse_hunks, parse_patch, pathspec,
    read_capped, read_checked, untracked_diff,
};
use crate::git::runner::{CmdKind, GitRunner, Stop};
use crate::repo::manager::{Repo, RepoManager, canonical, lock};
use crate::syntax::job::{Job, Side};
use crate::syntax::{MAX_FILE_BYTES, MAX_FILE_LINES, worker};

impl RepoManager {
    /// The diff of `path` (relative to the top of the worktree; `old_path`, its name before a
    /// rename or copy, when the list knows one) as `source` says, for view `view`; read up to
    /// gg's cap, or (`anyway`) up to the most it reads at all. See the module comment.
    ///
    /// `syntax`: its syntax colours are worked out too, after it, on threads of their own (the
    /// diff's `syntax` is the ticket they wait under: `crate::syntax::worker::colours`).
    ///
    /// `bad_request` for a path that is not plain and relative, an object name that is not a
    /// full one, or a worktree that is not one of the repository's; `path_missing` for a
    /// worktree whose folder is gone; `io` "Stopped." when a newer request for the same view
    /// took its place.
    #[allow(clippy::too_many_arguments)]
    pub async fn file_diff(
        &self,
        repo_id: u32,
        view: &str,
        source: &DiffSource,
        path: &str,
        old_path: Option<&str>,
        anyway: bool,
        syntax: bool,
    ) -> Result<FileDiff> {
        // The colours of the file the view showed are of no use now.
        worker::cancel(view);
        let repo = self.get(repo_id)?;
        check_relative(path)?;
        if let Some(old) = old_path {
            check_relative(old)?;
        }
        let stop = Stop::new();
        if let Some(older) = lock(&repo.diff_views).insert(view.to_owned(), stop.clone()) {
            older.stop();
        }
        let runner = repo.runner.with_stop(stop.clone());
        #[cfg(any(test, feature = "testutil", feature = "tool-path"))]
        {
            let delay = self
                .diff_delay_ms
                .load(std::sync::atomic::Ordering::Relaxed);
            if delay > 0 {
                tokio::select! {
                    () = tokio::time::sleep(std::time::Duration::from_millis(delay)) => {}
                    () = runner.stopped() => {
                        return Err(CoreError::new(ErrorCode::Io, crate::git::runner::STOPPED));
                    }
                }
            }
        }
        let snap = self.snapshot(repo_id).await;
        let read = match (source, snap) {
            (_, Err(e)) => Err(e),
            (
                DiffSource::Worktree {
                    worktree,
                    untracked,
                },
                Ok(snap),
            ) => {
                let dir = worktree_of(&snap, worktree)?;
                if *untracked {
                    read_untracked(&dir, path, anyway).await
                } else {
                    worktree_diff(&runner, &dir, path, old_path, anyway).await
                }
            }
            (DiffSource::Commits { from, to }, Ok(_)) => {
                commits_diff(&runner, &repo, from.as_deref(), to, path, old_path, anyway).await
            }
        };
        let colours_stop = Stop::new();
        let mut read = read.map(|(diff, sides)| {
            let job = if syntax {
                let colours_runner = repo.runner.with_stop(colours_stop.clone());
                colour_job(&diff, sides, colours_runner)
            } else {
                None
            };
            (diff, job)
        });
        {
            // Still this view's newest request: its colouring is registered (a read a newer
            // one replaced, finishing late, must not drop the newer one's), in the same step
            // as the view is let go, so no newer request comes in between.
            let mut views = lock(&repo.diff_views);
            if views.get(view).is_some_and(|s| Arc::ptr_eq(s, &stop)) {
                views.remove(view);
                if let Ok((diff, job)) = &mut read
                    && let Some(job) = job.take()
                {
                    diff.syntax = Some(worker::register(view, job, Some(colours_stop)));
                    lock(&repo.syntax_views).insert(view.to_owned());
                }
            }
        }
        read.map(|(diff, _)| diff)
    }

    /// Makes every diff wait this long before git starts (tests and the devserver only): a
    /// newer request for the same view ends the wait, as it would end git.
    #[cfg(any(test, feature = "testutil", feature = "tool-path"))]
    pub fn set_diff_delay(&self, delay: std::time::Duration) {
        self.diff_delay_ms.store(
            u64::try_from(delay.as_millis()).unwrap_or(u64::MAX),
            std::sync::atomic::Ordering::Relaxed,
        );
    }
}

/// A pull request's file `path` (`old_path` before a rename or copy, `status` its letter as
/// GitHub's list gave it) from `patch`, the lines GitHub gave for it (`None`: it gave none, as
/// for a large or binary file). `lines_changed`: GitHub's list counted lines added or removed;
/// a rename or a copy without lines is "no line changed" only when it counted none, else its
/// lines were left out and the view says so. `colours_for`: the view whose syntax colours of
/// it are worked out too (each hunk on its own: there is no file to colour whole).
pub fn patch_diff(
    path: &str,
    old_path: Option<&str>,
    status: EntryStatus,
    patch: Option<&str>,
    lines_changed: bool,
    colours_for: Option<&str>,
) -> FileDiff {
    if let Some(view) = colours_for {
        worker::cancel(view);
    }
    let hunks = patch.map(parse_hunks).unwrap_or_default();
    let mut diff = crate::git::diff::Section {
        path: path.to_owned(),
        old_path: old_path.map(str::to_owned),
        renamed: status == EntryStatus::R,
        copied: status == EntryStatus::C,
        new_file: status == EntryStatus::A,
        deleted: status == EntryStatus::D,
        hunks,
        ..Default::default()
    }
    .into_diff(false, false);
    diff.status = status;
    let only_moved = matches!(status, EntryStatus::R | EntryStatus::C) && !lines_changed;
    if patch.is_none_or(|p| p.trim().is_empty()) && !only_moved {
        diff.body = DiffBody::NotGiven;
    }
    if let (Some(view), DiffBody::Text { hunks, .. }) = (colours_for, &diff.body)
        // Past the caps (a minified or huge file): plain, and no colouring started at all.
        && crate::syntax::within_caps(hunks.iter().flat_map(|h| &h.lines).map(|l| l.text.as_str()))
    {
        let job = Job {
            path: path.to_owned(),
            hunks: hunks.clone(),
            old: None,
            new: None,
            alone: true,
        };
        diff.syntax = Some(worker::register(view, job, None));
    }
    diff
}

/// How many lines `hunks` hold.
fn lines_in(hunks: &[crate::dto::DiffHunk]) -> usize {
    hunks.iter().map(|h| h.lines.len()).sum()
}

/// What a diff's two sides are, for its syntax colours.
pub(crate) enum Sides {
    /// Nothing to colour from.
    None,
    /// A worktree's file: the old side its HEAD's blob (`None`: none, or not a plain file), the
    /// new side the file on the disk in `dir` (`on_disk`: a plain file is there).
    Worktree {
        dir: PathBuf,
        old: Option<String>,
        on_disk: bool,
    },
    /// An untracked file's content, as read for its diff.
    Untracked(Vec<u8>),
    /// Two commits' blobs, read in `cwd`.
    Commits {
        cwd: PathBuf,
        old: Option<String>,
        new: Option<String>,
    },
}

/// A plain file's mode (not a link, not a submodule).
fn is_file(mode: Option<&str>) -> bool {
    matches!(mode, Some("100644" | "100755" | "100664"))
}

/// The syntax colours' job for `diff` (read from `sides`, git run by `runner`): none when it
/// has no lines to colour, or more than the colours' cap.
fn colour_job(diff: &FileDiff, sides: Sides, runner: GitRunner) -> Option<Job> {
    let DiffBody::Text {
        hunks,
        truncated: false,
    } = &diff.body
    else {
        return None;
    };
    if lines_in(hunks) > 2 * MAX_FILE_LINES {
        return None;
    }
    let handle = tokio::runtime::Handle::try_current().ok()?;
    let blob = |cwd: &Path, id: String| -> Side {
        let (runner, handle, cwd) = (runner.clone(), handle.clone(), cwd.to_path_buf());
        Side {
            blob: Some(id.clone()),
            read: Box::new(move || read_blob(&handle, &runner, &cwd, &id)),
        }
    };
    let (old, new) = match sides {
        Sides::None => return None,
        Sides::Worktree { dir, old, on_disk } => {
            let old = old.map(|id| blob(&dir, id));
            let path = diff.path.clone();
            let new = on_disk.then(|| Side {
                blob: None,
                read: Box::new(move || read_on_disk(&dir, &path)),
            });
            (old, new)
        }
        Sides::Untracked(content) => (
            None,
            Some(Side {
                blob: None,
                read: Box::new(move || Some(content)),
            }),
        ),
        Sides::Commits { cwd, old, new } => {
            (old.map(|id| blob(&cwd, id)), new.map(|id| blob(&cwd, id)))
        }
    };
    if old.is_none() && new.is_none() {
        return None;
    }
    Some(Job {
        path: diff.path.clone(),
        hunks: hunks.clone(),
        old,
        new,
        alone: false,
    })
}

/// Blob `id`'s content, read with git in `cwd` up to the colours' caps (`None` past them).
fn read_blob(
    handle: &tokio::runtime::Handle,
    runner: &GitRunner,
    cwd: &Path,
    id: &str,
) -> Option<Vec<u8>> {
    let cap = Cap {
        bytes: MAX_FILE_BYTES,
        lines: MAX_FILE_LINES,
    };
    let read = handle
        .block_on(read_capped(runner, cwd, &["cat-file", "blob", id], cap))
        .ok()?;
    (!read.over && read.code == 0).then_some(read.out)
}

/// The file `path` of the worktree at `dir` as it is on the disk, found as an untracked file is
/// (inside the worktree only, no link followed); `None` when it is not a plain file there, or
/// is larger than the colours' cap.
fn read_on_disk(dir: &Path, path: &str) -> Option<Vec<u8>> {
    use std::io::Read;

    use super::untracked::{Found, open_inside};
    let root = canonical(dir);
    let names = resolve(&root, path).ok()??;
    let Ok(Found::File(file, size)) = open_inside(&root, &names) else {
        return None;
    };
    if size > MAX_FILE_BYTES as u64 {
        return None;
    }
    let mut content = Vec::new();
    file.take(MAX_FILE_BYTES as u64 + 1)
        .read_to_end(&mut content)
        .ok()?;
    (content.len() <= MAX_FILE_BYTES).then_some(content)
}

/// The folder of worktree `asked` of the repository whose snapshot is `snap`: one it lists,
/// not the bare repository, its folder there.
fn worktree_of(snap: &RepoSnapshot, asked: &Path) -> Result<PathBuf> {
    let target = canonical(asked);
    let Some(wt) = snap.worktrees.iter().find(|w| Path::new(&w.path) == target) else {
        return Err(CoreError::new(
            ErrorCode::BadRequest,
            format!("{} is not a worktree of this repository.", asked.display()),
        ));
    };
    if wt.bare {
        return Err(CoreError::new(
            ErrorCode::BadRequest,
            format!("{} is the bare repository itself.", asked.display()),
        ));
    }
    if wt.prunable || !target.is_dir() {
        return Err(CoreError::new(
            ErrorCode::PathMissing,
            format!(
                "The worktree {} is gone (its folder is missing).",
                asked.display()
            ),
        ));
    }
    Ok(target)
}

/// The pathspecs for `path` and the name it had before.
fn pathspecs(path: &str, old_path: Option<&str>) -> Vec<String> {
    let mut specs = vec![pathspec(path)];
    if let Some(old) = old_path.filter(|o| *o != path) {
        specs.push(pathspec(old));
    }
    specs
}

/// The empty tree's name in this repository (SHA-1 or SHA-256), as git computes it; nothing is
/// written.
async fn empty_tree(runner: &GitRunner, cwd: &Path) -> Result<String> {
    let out = runner
        .run(
            cwd,
            &["hash-object", "-t", "tree", "--stdin"],
            CmdKind::Read,
        )
        .await?;
    Ok(out.text().trim().to_owned())
}

/// The section of `out` that is `path`'s, when there is one: the one under that name, or
/// only when there is none and the output is `complete` (not cut at the cap: what was cut off
/// may be the one under its name), one under its old name; a name that was not valid UTF-8 is matched
/// as the UI got it (lossily). A change of kind (a file made a link, a link a file, a folder a
/// submodule) is two sections under the same name, the old one deleted and the new one made:
/// they are joined into one, its old mode and lines and its new ones (a `T`).
fn section_of(
    out: &[u8],
    path: &str,
    old_path: Option<&str>,
    complete: bool,
) -> Option<crate::git::diff::Section> {
    let sections = parse_patch(out);
    let mut mine = sections.iter().filter(|s| s.path == path).cloned();
    if let Some(mut first) = mine.next() {
        for next in mine {
            if first.deleted && next.new_file {
                first.deleted = false;
                first.new_mode = next.new_mode;
                first.new_blob = next.new_blob.clone();
                first.binary |= next.binary;
                first.hunks.extend(next.hunks);
            }
        }
        return Some(first);
    }
    let old = old_path.filter(|_| complete)?;
    sections
        .into_iter()
        .find(|s| s.old_path.as_deref() == Some(old) || s.path == old)
}

/// The file's size in bytes at `spec` (`<commit>:<path>`), when git can say.
async fn blob_size(runner: &GitRunner, cwd: &Path, spec: &str) -> Option<u64> {
    let out = runner
        .run_unchecked(cwd, &["cat-file", "-s", spec], CmdKind::Read)
        .await
        .ok()?;
    (out.code == 0).then(|| out.text().trim().parse().ok())?
}

/// The diff of `read` (git's output for the file) as the file's: too large past the cap
/// (`size` then said, as `size` finds it), cut when shown anyway past the most; unchanged
/// when git said nothing of it. Also each side's blob (when it is a plain file's), for its
/// syntax colours.
async fn finish(
    read: crate::git::diff::Capped,
    path: &str,
    old_path: Option<&str>,
    anyway: bool,
    conflicted: bool,
    size: impl std::future::Future<Output = Option<u64>>,
) -> (FileDiff, Blobs) {
    let section = section_of(&read.out, path, old_path, !read.over);
    let blobs = section.as_ref().map_or_else(Blobs::default, |s| Blobs {
        old: s
            .old_blob
            .clone()
            .filter(|_| is_file(s.old_mode.as_deref())),
        new: s
            .new_blob
            .clone()
            .filter(|_| is_file(s.new_mode.as_deref())),
        new_is_file: is_file(s.new_mode.as_deref()),
    });
    let diff = match section {
        // Its header is read even when its lines are not (what changed, its modes).
        Some(section) if read.over && !anyway => FileDiff {
            additions: 0,
            deletions: 0,
            body: DiffBody::TooLarge {
                size: size.await,
                can_show: true,
            },
            ..section.into_diff(conflicted, false)
        },
        Some(section) => section.into_diff(conflicted, read.over),
        // Cut before its own part: too large, or (shown anyway) too large even so.
        None if read.over => FileDiff {
            path: path.to_owned(),
            old_path: old_path.map(str::to_owned),
            status: EntryStatus::M,
            old_mode: None,
            new_mode: None,
            similarity: None,
            additions: 0,
            deletions: 0,
            conflicted,
            body: DiffBody::TooLarge {
                size: size.await,
                can_show: !anyway,
            },
            syntax: None,
        },
        None => FileDiff {
            path: path.to_owned(),
            old_path: old_path.map(str::to_owned),
            status: EntryStatus::M,
            old_mode: None,
            new_mode: None,
            similarity: None,
            additions: 0,
            deletions: 0,
            conflicted,
            body: DiffBody::Unchanged,
            syntax: None,
        },
    };
    (diff, blobs)
}

/// Each side's blob, when it is a plain file's; whether the new side is a plain file.
#[derive(Default)]
struct Blobs {
    old: Option<String>,
    new: Option<String>,
    new_is_file: bool,
}

/// `path` in the worktree at `dir` against its HEAD (the empty tree before the first commit),
/// with the repository's filters off; whether it has conflicts read alongside.
async fn worktree_diff(
    runner: &GitRunner,
    dir: &Path,
    path: &str,
    old_path: Option<&str>,
    anyway: bool,
) -> Result<(FileDiff, Sides)> {
    let filters = crate::ai::context::no_filters(runner, dir).await?;
    let specs = pathspecs(path, old_path);
    let diff_args = |base: &str| -> Vec<String> {
        let mut args = filters.clone();
        args.push("diff".to_owned());
        args.extend(DIFF_OPTIONS.iter().map(|s| (*s).to_owned()));
        args.push(base.to_owned());
        args.push("--".to_owned());
        args.extend(specs.iter().cloned());
        args
    };
    let cap = Cap::of(anyway);
    let unmerged = {
        let mut args = vec!["ls-files", "-u", "-z", "--"];
        args.push(&specs[0]);
        async move {
            runner
                .run_unchecked(dir, &args, CmdKind::Read)
                .await
                .is_ok_and(|o| o.code == 0 && !o.stdout.is_empty())
        }
    };
    let head_args = diff_args("HEAD");
    let head_args: Vec<&str> = head_args.iter().map(String::as_str).collect();
    let (read, conflicted) = tokio::join!(read_capped(runner, dir, &head_args, cap), unmerged);
    let mut read = read?;
    if !read.over && read.code != 0 {
        // Before the first commit there is no HEAD: against nothing, then.
        let unborn = runner
            .run_unchecked(
                dir,
                &["rev-parse", "-q", "--verify", "HEAD^{commit}"],
                CmdKind::Read,
            )
            .await?
            .code
            != 0;
        if !unborn {
            return Err(crate::git::runner::git_failed(
                &head_args,
                read.code,
                &read.stderr,
            ));
        }
        let empty = empty_tree(runner, dir).await?;
        let args = diff_args(&empty);
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        read = read_checked(runner, dir, &args, cap).await?;
    }
    let file = dir.join(path);
    let size = async move { std::fs::metadata(&file).ok().map(|m| m.len()) };
    let (diff, blobs) = finish(read, path, old_path, anyway, conflicted, size).await;
    let on_disk = blobs.new_is_file && diff.status != EntryStatus::D;
    let sides = Sides::Worktree {
        dir: dir.to_path_buf(),
        old: blobs.old,
        on_disk,
    };
    Ok((diff, sides))
}

/// `path` in commit `to` against commit `from` (the empty tree when `None`).
async fn commits_diff(
    runner: &GitRunner,
    repo: &Repo,
    from: Option<&str>,
    to: &str,
    path: &str,
    old_path: Option<&str>,
    anyway: bool,
) -> Result<(FileDiff, Sides)> {
    if !is_object_name(to) || from.is_some_and(|f| !is_object_name(f)) {
        return Err(CoreError::new(
            ErrorCode::BadRequest,
            "A diff compares two commits by their full names.",
        ));
    }
    let worktree = repo.worktree();
    let cwd = if worktree.is_dir() {
        worktree
    } else {
        repo.root.clone()
    };
    let from = match from {
        Some(f) => f.to_owned(),
        None => empty_tree(runner, &cwd).await?,
    };
    let specs = pathspecs(path, old_path);
    let mut args: Vec<&str> = vec!["diff-tree", "-r", "-p"];
    args.extend(DIFF_OPTIONS);
    args.extend([from.as_str(), to, "--"]);
    args.extend(specs.iter().map(String::as_str));
    let read = read_checked(runner, &cwd, &args, Cap::of(anyway)).await?;
    let size = async {
        if path.contains('\u{FFFD}') {
            return None;
        }
        match blob_size(runner, &cwd, &format!("{to}:{path}")).await {
            Some(n) => Some(n),
            None => {
                blob_size(
                    runner,
                    &cwd,
                    &format!("{from}:{}", old_path.unwrap_or(path)),
                )
                .await
            }
        }
    };
    let (diff, blobs) = finish(read, path, old_path, anyway, false, size).await;
    let sides = Sides::Commits {
        cwd,
        old: blobs.old,
        new: blobs.new,
    };
    Ok((diff, sides))
}

/// The untracked file `path` of the worktree at `dir`, read from the disk: only inside the
/// worktree, no link on the way followed and the file itself never followed if it is a link
/// (its target is what it holds, as git has it); see `repo/untracked.rs`. A name the UI got
/// lossily (not valid UTF-8) is found by reading its folder.
async fn read_untracked(dir: &Path, path: &str, anyway: bool) -> Result<(FileDiff, Sides)> {
    let dir = dir.to_path_buf();
    let path = path.to_owned();
    tokio::task::spawn_blocking(move || read_untracked_now(&dir, &path, anyway))
        .await
        .map_err(|e| {
            CoreError::new(ErrorCode::Io, "Could not read the file").with_detail(e.to_string())
        })?
}

/// The untracked file's diff, and its content (for its colours) when it is a plain file read
/// whole and not past the colours' cap.
fn read_untracked_now(dir: &Path, path: &str, anyway: bool) -> Result<(FileDiff, Sides)> {
    let (diff, content) = read_untracked_content(dir, path, anyway)?;
    let sides = match content {
        Some(c) if c.len() <= MAX_FILE_BYTES => Sides::Untracked(c),
        _ => Sides::None,
    };
    Ok((diff, sides))
}

fn read_untracked_content(
    dir: &Path,
    path: &str,
    anyway: bool,
) -> Result<(FileDiff, Option<Vec<u8>>)> {
    use std::io::Read;

    use super::untracked::{Found, Refused, open_inside};
    let missing = || FileDiff {
        path: path.to_owned(),
        old_path: None,
        status: EntryStatus::Untracked,
        old_mode: None,
        new_mode: None,
        similarity: None,
        additions: 0,
        deletions: 0,
        conflicted: false,
        body: DiffBody::Missing,
        syntax: None,
    };
    let root = canonical(dir);
    let Some(names) = resolve(&root, path)? else {
        return Ok((missing(), None));
    };
    let cap = Cap::of(anyway);
    let found = open_inside(&root, &names).map_err(|e| match e {
        Refused::Outside => CoreError::new(
            ErrorCode::BadRequest,
            format!("\u{201c}{path}\u{201d} is not a path inside the worktree."),
        ),
        Refused::Io(e) => CoreError::new(ErrorCode::Io, format!("Could not read {path}"))
            .with_detail(e.to_string()),
    })?;
    match found {
        Found::Missing => Ok((missing(), None)),
        Found::Link(target) => {
            let text = target.to_string_lossy().into_owned();
            Ok((
                untracked_diff(
                    path,
                    text.as_bytes(),
                    true,
                    text.len() as u64,
                    false,
                    anyway,
                ),
                None,
            ))
        }
        Found::Folder => {
            // A repository inside this one, not added: git lists its folder.
            let mut d = missing();
            d.new_mode = Some("160000".to_owned());
            d.body = DiffBody::Submodule {
                old: None,
                new: None,
            };
            Ok((d, None))
        }
        Found::Special => {
            let mut d = missing();
            d.body = DiffBody::NoText;
            Ok((d, None))
        }
        Found::File(file, size) => {
            let mut content = Vec::new();
            file.take(cap.bytes as u64 + 1)
                .read_to_end(&mut content)
                .map_err(|e| {
                    CoreError::new(ErrorCode::Io, format!("Could not read {path}"))
                        .with_detail(e.to_string())
                })?;
            let over = content.len() > cap.bytes;
            content.truncate(cap.bytes);
            let diff = untracked_diff(path, &content, false, size, over, anyway);
            Ok((diff, (!over).then_some(content)))
        }
    }
}

/// The names of `path` under `root`, each as given or (one the UI got lossily, with U+FFFD)
/// the name of the entry of its folder that reads the same; `None` when there is no such
/// entry. Several that read the same are refused (which one the UI meant cannot be told).
/// Only names are found here; nothing is opened by this path (see `open_inside`), and no
/// folder behind a link is listed: past one, the names stay as given, for `open_inside` to
/// refuse the link.
fn resolve(root: &Path, path: &str) -> Result<Option<Vec<OsString>>> {
    let mut at = root.to_path_buf();
    let mut names = Vec::new();
    let mut linked = false;
    for c in Path::new(path).components() {
        let Component::Normal(name) = c else {
            continue;
        };
        let lossy = name.to_string_lossy();
        let name = if lossy.contains('\u{FFFD}') && !linked {
            let Ok(entries) = std::fs::read_dir(&at) else {
                return Ok(None);
            };
            let mut found = entries
                .filter_map(|e| e.ok())
                .map(|e| e.file_name())
                .filter(|n| n.to_string_lossy() == lossy);
            let Some(one) = found.next() else {
                return Ok(None);
            };
            if found.next().is_some() {
                return Err(CoreError::new(
                    ErrorCode::BadRequest,
                    format!(
                        "Several files in its folder read as \u{201c}{path}\u{201d}: gg cannot tell which to show."
                    ),
                ));
            }
            one
        } else {
            name.to_os_string()
        };
        at.push(&name);
        linked = linked || std::fs::symlink_metadata(&at).is_ok_and(|m| m.file_type().is_symlink());
        names.push(name);
    }
    Ok(Some(names))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pull_requests_file_reads_from_githubs_lines() {
        let d = patch_diff(
            "src/a.ts",
            None,
            EntryStatus::M,
            Some("@@ -1,2 +1,2 @@\n a\n-b\n+c"),
            true,
            None,
        );
        assert_eq!((d.additions, d.deletions), (1, 1));
        assert!(matches!(d.body, DiffBody::Text { .. }));
        // Left out by GitHub (large, binary): said so.
        let d = patch_diff("logo.png", None, EntryStatus::A, None, false, None);
        assert_eq!(d.body, DiffBody::NotGiven);
        assert_eq!(d.status, EntryStatus::A);
        // A rename with no change of lines: nothing to show but the rename.
        let d = patch_diff("b.md", Some("a.md"), EntryStatus::R, None, false, None);
        assert_eq!(d.body, DiffBody::NoText);
        assert_eq!(d.old_path.as_deref(), Some("a.md"));
        // A rename whose changed lines GitHub left out: said to be left out, still a rename.
        for status in [EntryStatus::R, EntryStatus::C] {
            let d = patch_diff("b.md", Some("a.md"), status, None, true, None);
            assert_eq!(d.body, DiffBody::NotGiven);
            assert_eq!(d.status, status);
            assert_eq!(d.old_path.as_deref(), Some("a.md"));
        }
    }

    /// A pull request's lines past the colours' caps (a very long line, too many bytes): no
    /// colouring is started for them at all.
    #[test]
    fn a_pull_requests_lines_past_the_caps_start_no_colouring() {
        let long = format!(
            "@@ -1 +1 @@\n-a\n+{}\n",
            "x".repeat(crate::syntax::MAX_LINE_BYTES + 1)
        );
        let many: String = std::iter::once("@@ -0,0 +1,12000 @@\n".to_owned())
            .chain((0..12_000).map(|i| format!("+let v{i} = \"{}\";\n", "y".repeat(100))))
            .collect();
        for patch in [&long, &many] {
            let d = patch_diff(
                "a.ts",
                None,
                EntryStatus::M,
                Some(patch),
                true,
                Some("test-caps"),
            );
            assert!(matches!(d.body, DiffBody::Text { .. }));
            assert_eq!(d.syntax, None);
        }
        let d = patch_diff(
            "a.ts",
            None,
            EntryStatus::M,
            Some("@@ -1 +1 @@\n-a\n+b\n"),
            true,
            Some("test-caps"),
        );
        assert!(d.syntax.is_some(), "within the caps: coloured");
    }

    /// The old name's part stands in only when the output is whole: cut at the cap, the part
    /// under the name asked for may be what was cut off.
    #[test]
    fn the_old_names_part_only_from_whole_output() {
        let out = b"diff --git a/a.txt b/a.txt\ndeleted file mode 100644\n--- a/a.txt\n+++ /dev/null\n@@ -1 +0,0 @@\n-x\n";
        assert_eq!(
            section_of(out, "z.txt", Some("a.txt"), true).map(|s| s.path),
            Some("a.txt".to_owned())
        );
        assert!(section_of(out, "z.txt", Some("a.txt"), false).is_none());
    }

    #[test]
    fn several_names_go_together_once() {
        assert_eq!(pathspecs("a", Some("a")), [":(literal)a"]);
        assert_eq!(
            pathspecs("new", Some("old")),
            [":(literal)new", ":(literal)old"]
        );
    }
}

//! Discarding the uncommitted changes of chosen files, and stashing chosen files: both set
//! exactly the files chosen aside, each by its own name (never a pattern).
//!
//! What is set aside is kept first, in a commit shaped like a stash's: HEAD's files with
//! the chosen ones as the working tree has them (a new file, a deletion and a rename
//! included), built in a temporary index the way a commit of those files is. Only then are
//! the files put back as HEAD has them. A stash of chosen files puts that commit in the
//! stash list; a discard leaves it out of every list, and the outcome's Undo applies it
//! again (git removes a commit nothing refers to in its own time, weeks later by default).
//! git's own `stash push -- <paths>` is not used: it refuses a file whose deletion or rename
//! is staged, and matches names as patterns.

use std::collections::BTreeSet;

use crate::dto::{Danger, DangerKind, EntryStatus, FileEntry, OpHint, Undo};
use crate::error::{CoreError, ErrorCode, Result};
use crate::git::runner::{CmdKind, GitOutput, GitRunner};
use crate::notice::{note_of, path, said, telling_line};
use crate::ops::commit::{
    NO_IDENTITY, Scratch, changed_files, chunks_by, files, is_ticked, output, path_chunks, stage,
    update_index,
};
use crate::ops::danger::fnv1a;
use crate::ops::explain::{file_list, recognised};
use crate::ops::local::{current_branch, head_commit};
use crate::ops::{OpCtx, Step};

/// The changed files among `paths`, as git sees them now.
async fn chosen(ctx: &OpCtx<'_>, paths: &[String]) -> Result<Vec<FileEntry>> {
    let ticked: BTreeSet<&str> = paths.iter().map(String::as_str).collect();
    Ok(changed_files(ctx)
        .await?
        .into_iter()
        .filter(|e| is_ticked(e, &ticked))
        .collect())
}

/// The names git is given for `entries`: each one's path, and a rename's old name with it.
fn names(entries: &[FileEntry]) -> Vec<&str> {
    let mut names: BTreeSet<&str> = BTreeSet::new();
    for entry in entries {
        names.insert(&entry.path);
        if entry.status == EntryStatus::R
            && let Some(orig) = &entry.orig_path
        {
            names.insert(orig);
        }
    }
    names.into_iter().collect()
}

/// Why `paths` cannot be discarded (`what`: "discarded") or stashed now, if they cannot:
/// there is no commit to go back to, a file has conflicts, or one's name is not UTF-8.
pub(crate) async fn refused(
    ctx: &OpCtx<'_>,
    paths: &[String],
    title: &str,
) -> Result<Option<String>> {
    if head_commit(ctx).await?.is_none() {
        return Ok(Some(said(
            title,
            "This branch has no commit yet, so there is nothing to go back to.",
        )));
    }
    let entries = chosen(ctx, paths).await?;
    if let Some(odd) = entries.iter().find(|e| !e.committable) {
        return Ok(Some(said(
            title,
            format!(
                "The name of {} is not valid UTF-8, which gg cannot hand back to git exactly; \
                 use a terminal for it.",
                path(&odd.path)
            ),
        )));
    }
    // A rename's old name taken again by a new file: putting the rename back would write
    // over that file, unless it is chosen too (and so kept with the rest).
    if let Some((renamed, orig)) = entries.iter().find_map(|e| {
        let orig = e
            .orig_path
            .as_deref()
            .filter(|_| e.status == EntryStatus::R)?;
        let taken = std::fs::symlink_metadata(ctx.cwd.join(orig)).is_ok();
        (taken && !entries.iter().any(|other| other.path == orig)).then_some((&e.path, orig))
    }) {
        return Ok(Some(said(
            title,
            format!(
                "{} was renamed to {}, and a new {} is there now. Choose it too, or move it \
                 away first.",
                path(orig),
                path(renamed),
                path(orig)
            ),
        )));
    }
    let conflicted: Vec<String> = entries
        .iter()
        .filter(|e| e.status == EntryStatus::U)
        .map(|e| path(&e.path))
        .collect();
    if !conflicted.is_empty() {
        let named: Vec<&str> = conflicted.iter().map(String::as_str).collect();
        return Ok(Some(said(
            title,
            format!(
                "{} still {} conflicts. Resolve them first.",
                file_list(&named),
                if named.len() == 1 { "has" } else { "have" }
            ),
        )));
    }
    Ok(None)
}

/// `discard_changes`, always: the message says what happens to the files; the token is the
/// files as they are (which, their state, their size and time), so a file that changed
/// since is asked about again.
pub(crate) async fn danger(ctx: &OpCtx<'_>, paths: &[String]) -> Result<Vec<Danger>> {
    let entries = chosen(ctx, paths).await?;
    if entries.is_empty() {
        return Ok(Vec::new()); // the body says there is nothing to discard
    }
    let new = entries
        .iter()
        .filter(|e| matches!(e.status, EntryStatus::Untracked | EntryStatus::A))
        .count();
    let what = if entries.len() == 1 {
        let entry = &entries[0];
        let named = format!("\u{201c}{}\u{201d}", entry.path);
        if new == 1 {
            format!("{named} is a new file: discarding it deletes it.")
        } else if entry.status == EntryStatus::D {
            format!(
                "{named} was deleted: discarding that brings it back as the last commit has it."
            )
        } else {
            format!("The changes in {named} are discarded: it is as the last commit has it again.")
        }
    } else if new == entries.len() {
        format!("{} are new: discarding them deletes them.", files(new))
    } else if new == 0 {
        format!(
            "The changes in {} are discarded: they are as the last commit has them again.",
            files(entries.len())
        )
    } else {
        format!(
            "The changes in {} are discarded: they are as the last commit has them again. \
             {} deleted.",
            files(entries.len()),
            if new == 1 {
                "The new file among them is".to_owned()
            } else {
                format!("The {new} new files among them are")
            }
        )
    };
    let mut seen = String::new();
    for entry in &entries {
        let stat = std::fs::symlink_metadata(ctx.cwd.join(&entry.path)).ok();
        let (len, modified) = stat.map_or((0, 0), |m| {
            let modified = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_nanos());
            (m.len(), modified)
        });
        seen.push_str(&format!(
            "{}\0{:?}\0{len}\0{modified}\n",
            entry.path, entry.status
        ));
    }
    Ok(vec![Danger {
        kind: DangerKind::DiscardChanges,
        message: what,
        detail: None,
        token: Some(format!("{:016x}", fnv1a(seen.as_bytes()))),
    }])
}

/// What was set aside of some files: a commit shaped like a stash's (`kept`), which
/// `stash apply` puts back, and how many files it holds.
pub(crate) struct SetAside {
    pub kept: String,
    pub count: usize,
}

/// git's output for a step that failed, as the failed step `title` (nothing was changed
/// unless the title says otherwise).
fn step_failed(title: &str, args: &[&str], out: &GitOutput) -> Step {
    let detail = output(out);
    let has = |needle: &str| detail.contains(needle);
    let message = if has("Please tell me who you are")
        || has("unable to auto-detect email address")
        || has("unable to auto-detect name")
        || has("empty ident name")
    {
        said(title, note_of(NO_IDENTITY))
    } else {
        recognised(args, &detail).unwrap_or_else(|| {
            said(
                title,
                telling_line(&detail).unwrap_or_else(|| "git failed.".to_owned()),
            )
        })
    };
    Step::Failed {
        message,
        detail,
        hints: Vec::new(),
    }
}

/// Runs `args` with `runner` (a write); the failed step `title` when git fails.
async fn must(
    ctx: &OpCtx<'_>,
    runner: &GitRunner,
    args: &[&str],
    title: &str,
) -> Result<std::result::Result<GitOutput, Step>> {
    let out = runner.run_unchecked(&ctx.cwd, args, CmdKind::Write).await?;
    Ok(if out.code == 0 {
        Ok(out)
    } else {
        Err(step_failed(title, args, &out))
    })
}

/// Which of `names` HEAD has: each with its mode and object there.
async fn in_head(ctx: &OpCtx<'_>, names: &[&str]) -> Result<Vec<(String, String, String)>> {
    let mut found = Vec::new();
    for chunk in path_chunks(names) {
        let mut args = vec!["--literal-pathspecs", "ls-tree", "-z", "HEAD", "--"];
        args.extend_from_slice(chunk);
        let out = ctx.read(&args).await?;
        if out.code != 0 {
            return Err(
                CoreError::new(ErrorCode::GitFailed, "Could not read the last commit.")
                    .with_detail(out.stderr),
            );
        }
        // `<mode> <type> <object>\t<path>`, NUL after each.
        for record in out.stdout.split(|&b| b == 0).filter(|r| !r.is_empty()) {
            let record = String::from_utf8_lossy(record);
            let Some((meta, path)) = record.split_once('\t') else {
                continue;
            };
            let mut parts = meta.split(' ');
            if let (Some(mode), Some(_), Some(object)) = (parts.next(), parts.next(), parts.next())
            {
                found.push((mode.to_owned(), object.to_owned(), path.to_owned()));
            }
        }
    }
    Ok(found)
}

/// Where the versions of the files a commit keeps are taken from.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Worktree,
    /// The staging area: for files the working tree has as HEAD does, with another version
    /// staged.
    Index,
}

/// Whether the staging area has a version of one of `entries` other than HEAD's.
async fn staged_differs(ctx: &OpCtx<'_>, entries: &[FileEntry]) -> Result<bool> {
    let names = names(entries);
    for chunk in path_chunks(&names) {
        let mut args = vec![
            "--literal-pathspecs",
            "diff-index",
            "--cached",
            "--quiet",
            "HEAD",
            "--",
        ];
        args.extend_from_slice(chunk);
        if ctx.read(&args).await?.code == 1 {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Puts the staging area's versions of `names` (and the removal of one it does not have) in
/// the temporary index `temp`.
async fn copy_staged(
    ctx: &OpCtx<'_>,
    temp: &GitRunner,
    names: &[&str],
    title: &str,
) -> Result<std::result::Result<(), Step>> {
    let mut staged: Vec<(String, String, String)> = Vec::new();
    for chunk in path_chunks(names) {
        let mut args = vec!["--literal-pathspecs", "ls-files", "-s", "-z", "--"];
        args.extend_from_slice(chunk);
        let out = ctx.read(&args).await?;
        if out.code != 0 {
            return Ok(Err(step_failed(title, &args, &out)));
        }
        // `<mode> <object> <stage>\t<path>`, NUL after each.
        for record in out.stdout.split(|&b| b == 0).filter(|r| !r.is_empty()) {
            let record = String::from_utf8_lossy(record);
            let Some((meta, path)) = record.split_once('\t') else {
                continue;
            };
            let mut parts = meta.split(' ');
            if let (Some(mode), Some(object)) = (parts.next(), parts.next()) {
                staged.push((mode.to_owned(), object.to_owned(), path.to_owned()));
            }
        }
    }
    let absent: Vec<&str> = names
        .iter()
        .copied()
        .filter(|n| !staged.iter().any(|(_, _, p)| p == n))
        .collect();
    if let Some((args, out)) = update_index(ctx, temp, &["--force-remove"], &absent).await? {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        return Ok(Err(step_failed(title, &args, &out)));
    }
    for chunk in chunks_by(&staged, |(mode, object, path)| {
        mode.len() + object.len() + path.len() + 15
    }) {
        let mut args = vec!["update-index", "--add", "--replace"];
        for (mode, object, path) in chunk {
            args.extend(["--cacheinfo", mode.as_str(), object.as_str(), path.as_str()]);
        }
        let out = temp.run_unchecked(&ctx.cwd, &args, CmdKind::Write).await?;
        if out.code != 0 {
            return Ok(Err(step_failed(title, &args, &out)));
        }
    }
    Ok(Ok(()))
}

/// Makes the commit that keeps the changes of `entries` (the changed files chosen), without
/// changing anything: a tree of HEAD with exactly those files as `source` has them (built in
/// a temporary index, each file by its own name, as a commit of them would be), in a commit
/// shaped like a stash's, so that `stash apply` and `stash pop` take it. Its message is
/// `message` after the branch, as git writes a stash's.
async fn keep_from(
    ctx: &OpCtx<'_>,
    entries: &[FileEntry],
    message: &str,
    title: &str,
    source: Source,
) -> Result<std::result::Result<String, Step>> {
    let Some(head) = head_commit(ctx).await? else {
        return Ok(Err(Step::Failed {
            message: said(title, "This branch has no commit yet."),
            detail: String::new(),
            hints: Vec::new(),
        }));
    };
    let scratch = Scratch::new(ctx).await?;
    let output_to = format!("--index-output={}", scratch.index().display());
    let args = ["read-tree", "--reset", output_to.as_str(), head.as_str()];
    if let Err(step) = must(ctx, &ctx.runner, &args, title).await? {
        return Ok(Err(step));
    }
    let temp = ctx.runner.with_index_file(&scratch.index());
    let chosen: Vec<&FileEntry> = entries.iter().collect();
    if source == Source::Index {
        if let Err(step) = copy_staged(ctx, &temp, &names(entries), title).await? {
            return Ok(Err(step));
        }
    } else if let Some(Step::Failed { detail, .. }) = stage(ctx, &temp, &chosen).await? {
        return Ok(Err(Step::Failed {
            message: said(
                title,
                telling_line(&detail).unwrap_or_else(|| "git failed.".to_owned()),
            ),
            detail,
            hints: Vec::new(),
        }));
    }
    let tree = match must(ctx, &temp, &["write-tree"], title).await? {
        Ok(out) => out.text().trim().to_owned(),
        Err(step) => return Ok(Err(step)),
    };
    let on = match current_branch(ctx).await? {
        Some(branch) => branch,
        None => "(no branch)".to_owned(),
    };
    // Setting changes aside is not committing: where git has not been told who the user is,
    // the commit that keeps them is made under a stand-in, as git's own stash does.
    let mut maker = ctx.runner.clone();
    for who in ["AUTHOR", "COMMITTER"] {
        let ident = format!("GIT_{who}_IDENT");
        if ctx.read(&["var", ident.as_str()]).await?.code != 0 {
            let (name, email): (&'static str, &'static str) = if who == "AUTHOR" {
                ("GIT_AUTHOR_NAME", "GIT_AUTHOR_EMAIL")
            } else {
                ("GIT_COMMITTER_NAME", "GIT_COMMITTER_EMAIL")
            };
            maker = maker.with_env(name, "gg").with_env(email, "gg@localhost");
        }
    }
    let head_tree = format!("{head}^{{tree}}");
    // A stash is a commit of the files on two parents: HEAD, and a commit of the staging
    // area (here HEAD's own files: nothing of the staging area is kept or changed back).
    let index_message = scratch.file("index-message", format!("index on {on}\n").as_bytes())?;
    let args = [
        "commit-tree",
        "-p",
        head.as_str(),
        "-F",
        index_message.as_str(),
        head_tree.as_str(),
    ];
    let index_commit = match must(ctx, &maker, &args, title).await? {
        Ok(out) => out.text().trim().to_owned(),
        Err(step) => return Ok(Err(step)),
    };
    let kept_message = scratch.file("message", format!("On {on}: {message}\n").as_bytes())?;
    let args = [
        "commit-tree",
        "-p",
        head.as_str(),
        "-p",
        index_commit.as_str(),
        "-F",
        kept_message.as_str(),
        tree.as_str(),
    ];
    Ok(match must(ctx, &maker, &args, title).await? {
        Ok(out) => Ok(out.text().trim().to_owned()),
        Err(step) => Err(step),
    })
}

/// How putting files back as HEAD has them went.
enum Cleared {
    Done,
    /// Nothing was changed, and why.
    Blocked(String),
    /// A step failed, with some of the files perhaps put back already: why (a sentence), and
    /// git's output.
    Failed {
        why: String,
        detail: String,
    },
}

/// Why git's failed step (`args`, `out`) failed, as [`Cleared::Failed`].
fn git_failed(args: &[&str], out: &GitOutput) -> Cleared {
    let detail = output(out);
    let why = recognised(args, &detail)
        .map(|known| note_of(&known).to_owned())
        .or_else(|| telling_line(&detail))
        .unwrap_or_else(|| "git failed.".to_owned());
    Cleared::Failed { why, detail }
}

/// Whether the folder `dir` (named `rel` from the worktree, `/` between its parts) holds a
/// file that is not one of `chosen`.
fn holds_another(dir: &std::path::Path, rel: &str, chosen: &BTreeSet<&str>) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return true; // unreadable: not known to be only the chosen files
    };
    for entry in entries {
        let Ok(entry) = entry else {
            return true;
        };
        let name = entry.file_name();
        let rel = format!("{rel}/{}", name.to_string_lossy());
        let is_dir = entry.file_type().is_ok_and(|t| t.is_dir());
        if is_dir {
            if holds_another(&entry.path(), &rel, chosen) {
                return true;
            }
        } else if !chosen.contains(rel.as_str()) {
            return true;
        }
    }
    false
}

/// What is in the way of writing `restored` (files HEAD has) again, that writing them would
/// delete although it was not chosen (`chosen`: the names set aside): a folder where the
/// file was, with other files in it, or a file where one of its folders was. git's forced
/// checkout removes either without a word.
fn in_the_way(ctx: &OpCtx<'_>, restored: &[&str], chosen: &BTreeSet<&str>) -> Option<String> {
    for name in restored {
        let full = ctx.cwd.join(name);
        if std::fs::symlink_metadata(&full).is_ok_and(|m| m.is_dir())
            && holds_another(&full, name, chosen)
        {
            return Some(format!(
                "{} is a folder now, with files in it that were not chosen: putting the file \
                 back would delete them. Move them away first.",
                path(name)
            ));
        }
        let mut above = name.rsplit_once('/').map(|(dir, _)| dir);
        while let Some(dir) = above {
            let there = std::fs::symlink_metadata(ctx.cwd.join(dir));
            if there.is_ok_and(|m| !m.is_dir()) && !chosen.contains(dir) {
                return Some(format!(
                    "{} is a file now, where {} needs a folder: putting it back would delete \
                     that file. Move it away first.",
                    path(dir),
                    path(name)
                ));
            }
            above = dir.rsplit_once('/').map(|(dir, _)| dir);
        }
    }
    None
}

/// Puts the files of `entries` back as HEAD has them, in the working tree and the staging
/// area, each by its own name: one HEAD has is written again from it, one it does not have
/// (a new file, a rename's new name) is removed, with the folders that leaves empty.
async fn clear(ctx: &OpCtx<'_>, entries: &[FileEntry]) -> Result<Cleared> {
    let names = names(entries);
    let committed = in_head(ctx, &names).await?;
    let has: BTreeSet<&str> = committed.iter().map(|(_, _, path)| path.as_str()).collect();
    let gone: Vec<&str> = names.iter().copied().filter(|n| !has.contains(n)).collect();
    let restored: Vec<&str> = committed.iter().map(|(_, _, path)| path.as_str()).collect();
    let chosen: BTreeSet<&str> = names.iter().copied().collect();
    if let Some(why) = in_the_way(ctx, &restored, &chosen) {
        return Ok(Cleared::Blocked(why));
    }
    // The first write: from here on a Stop keeps the outcome that says where the changes are.
    // One that came while the files were looked at is a plain Stop: nothing changed.
    ctx.begin_writes()?;
    if let Some((args, out)) = update_index(ctx, &ctx.runner, &["--force-remove"], &gone).await? {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        return Ok(git_failed(&args, &out));
    }
    for name in &gone {
        let file = ctx.cwd.join(name);
        if std::fs::symlink_metadata(&file).is_ok_and(|m| !m.is_dir())
            && let Err(e) = std::fs::remove_file(&file)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            return Ok(Cleared::Failed {
                why: format!("{} could not be deleted ({e}).", path(name)),
                detail: String::new(),
            });
        }
        // The folders it was alone in go too (a folder with anything left stays).
        let mut folder = file.parent();
        while let Some(dir) = folder.filter(|d| *d != ctx.cwd && d.starts_with(&ctx.cwd)) {
            if std::fs::remove_dir(dir).is_err() {
                break;
            }
            folder = dir.parent();
        }
    }
    for chunk in chunks_by(&committed, |(mode, object, path)| {
        mode.len() + object.len() + path.len() + 15
    }) {
        let mut args = vec!["update-index", "--add", "--replace"];
        for (mode, object, path) in chunk {
            args.extend(["--cacheinfo", mode.as_str(), object.as_str(), path.as_str()]);
        }
        let out = ctx.git(&args).await?;
        if out.code != 0 {
            return Ok(git_failed(&args, &out));
        }
    }
    for chunk in path_chunks(&restored) {
        let mut args = vec!["checkout-index", "--force", "--"];
        args.extend_from_slice(chunk);
        let out = ctx.git(&args).await?;
        if out.code != 0 {
            return Ok(git_failed(&args, &out));
        }
    }
    Ok(Cleared::Done)
}

/// Puts the commit `kept` (see [`keep`]) in the stash list as "On <branch>: `message`".
/// Whether it is there now; an error of running git is a no.
pub(crate) async fn store(ctx: &OpCtx<'_>, kept: &str, message: &str) -> bool {
    let on = branch_or_none(ctx)
        .await
        .unwrap_or_else(|_| "(no branch)".to_owned());
    let saved = format!("--message=On {on}: {message}");
    // Past a Stop: the files may be put back already, and the list is where their changes
    // are said to be.
    ctx.git_unstopped(&["stash", "store", saved.as_str(), kept])
        .await
        .is_ok_and(|out| out.code == 0)
}

/// Where the changes kept in commit `kept` are, said when it could not be put in the stash
/// list: with its name they are not lost.
pub(crate) fn kept_in(kept: &str) -> String {
    format!(
        "Their changes are in commit {}: git stash apply {} puts them back.",
        crate::notice::name(crate::ops::local::short(kept)),
        crate::ops::local::short(kept)
    )
}

/// Sets the changed files among `paths` aside: their changes are kept in a commit (see
/// [`keep`]) and the files put back as HEAD has them. `Ok(Ok(None))` when none of them has a
/// change now; the failed step when git fails. When the files could only partly be put back,
/// what was kept is saved as a stash, so nothing is lost, and the step says so.
pub(crate) async fn set_aside(
    ctx: &OpCtx<'_>,
    paths: &[String],
    message: &str,
    title: &str,
) -> Result<std::result::Result<Option<SetAside>, Step>> {
    let entries = chosen(ctx, paths).await?;
    if entries.is_empty() {
        return Ok(Ok(None));
    }
    let kept = match keep_from(ctx, &entries, message, title, Source::Worktree).await? {
        Ok(kept) => kept,
        Err(step) => return Ok(Err(step)),
    };
    // Nothing of the files differs from HEAD (a file touched, not changed): what is staged of
    // them may still differ (a staged version, the file then put back as it was). That is
    // kept instead.
    let same = ctx
        .read(&["diff-tree", "--quiet", "HEAD", kept.as_str(), "--"])
        .await?;
    let kept = if same.code != 0 {
        kept
    } else if staged_differs(ctx, &entries).await? {
        match keep_from(ctx, &entries, message, title, Source::Index).await? {
            Ok(kept) => kept,
            Err(step) => return Ok(Err(step)),
        }
    } else {
        return Ok(Ok(None));
    };
    // Once `clear` has begun writing, the files may be gone from the working tree: whatever
    // fails then, even git not running at all or a Stop, what was kept is said (as a stash,
    // or by its commit). Before that, a Stop is a Stop: nothing was changed.
    let cleared = match clear(ctx, &entries).await {
        Ok(cleared) => cleared,
        Err(e) if !ctx.outcome_kept() => return Err(e),
        Err(e) => Cleared::Failed {
            why: e.message,
            detail: e.detail.unwrap_or_default(),
        },
    };
    match cleared {
        Cleared::Done => Ok(Ok(Some(SetAside {
            kept,
            count: entries.len(),
        }))),
        Cleared::Blocked(why) => Ok(Err(Step::Failed {
            message: said(title, why),
            detail: String::new(),
            hints: Vec::new(),
        })),
        Cleared::Failed { why, detail } => {
            let note = if store(ctx, &kept, message).await {
                format!(
                    "{} Some of the files may be back as the last commit has them; all their \
                     changes are kept as the newest stash.",
                    crate::notice::as_sentence(&why)
                )
            } else {
                format!("{} {}", crate::notice::as_sentence(&why), kept_in(&kept))
            };
            Ok(Err(Step::Failed {
                message: said("The files could not all be put back", note),
                detail,
                hints: Vec::new(),
            }))
        }
    }
}

/// The branch checked out, as git names it in a stash's message.
pub(crate) async fn branch_or_none(ctx: &OpCtx<'_>) -> Result<String> {
    Ok(current_branch(ctx)
        .await?
        .unwrap_or_else(|| "(no branch)".to_owned()))
}

/// The error for files with nothing to discard or stash.
pub(crate) fn nothing(what: &str) -> CoreError {
    CoreError::new(
        ErrorCode::NothingToDo,
        format!("Nothing to {what}: those files have no changes now."),
    )
}

/// Checks a discard without git: some path, each inside the worktree.
pub(crate) fn check(paths: &[String]) -> Result<()> {
    if paths.is_empty() {
        return Err(CoreError::new(
            ErrorCode::NothingToDo,
            "Nothing to discard: no file was chosen.",
        ));
    }
    check_paths(paths)
}

/// Checks that each of `paths` names something inside the worktree.
pub(crate) fn check_paths(paths: &[String]) -> Result<()> {
    use std::path::{Component, Path};
    for path in paths {
        let inside = !path.is_empty()
            && !path.contains('\0')
            && Path::new(path)
                .components()
                .all(|c| matches!(c, Component::Normal(_)));
        if !inside {
            return Err(CoreError::new(
                ErrorCode::BadRequest,
                format!("\u{201c}{path}\u{201d} is not a path in the worktree."),
            ));
        }
    }
    Ok(())
}

/// Discards the uncommitted changes of `paths` (see the module comment; only once
/// confirmed).
pub(crate) async fn discard(
    ctx: &OpCtx<'_>,
    paths: &[String],
    confirmed: &[Danger],
) -> Result<Step> {
    // Only what the user was asked about is discarded: files that changed since (one that
    // had no change then, saved by an editor meanwhile) are asked about again.
    let asked = confirmed
        .iter()
        .find(|d| d.kind == DangerKind::DiscardChanges)
        .and_then(|d| d.token.as_deref());
    let now = danger(ctx, paths).await?;
    let now = now.first().and_then(|d| d.token.as_deref());
    match (asked, now) {
        (_, None) => return Err(nothing("discard")),
        (Some(asked), Some(now)) if asked == now => {}
        _ => {
            return Ok(Step::Failed {
                message: said(
                    "Nothing was discarded",
                    "The files changed since you were asked. Look again, then try once more.",
                ),
                detail: String::new(),
                hints: Vec::new(),
            });
        }
    }
    let aside =
        match set_aside(ctx, paths, "gg: discarded changes", "Nothing was discarded").await? {
            Ok(Some(aside)) => aside,
            Ok(None) => return Err(nothing("discard")),
            Err(step) => return Ok(step),
        };
    Ok(Step::DoneWith {
        message: said(
            format!("Discarded the changes in {}", files(aside.count)),
            if aside.count == 1 {
                "It is as the last commit has it."
            } else {
                "They are as the last commit has them."
            },
        ),
        detail: None,
        hints: vec![OpHint::Undo {
            undo: Undo::Discard { kept: aside.kept },
        }],
    })
}

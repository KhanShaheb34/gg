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

/// Makes the commit that keeps the changes of `entries` (the changed files chosen), without
/// changing anything: a tree of HEAD with exactly those files as the working tree has them
/// (built in a temporary index, each file by its own name, as a commit of them would be),
/// in a commit shaped like a stash's, so that `stash apply` and `stash pop` take it. Its
/// message is `message` after the branch, as git writes a stash's.
async fn keep(
    ctx: &OpCtx<'_>,
    entries: &[FileEntry],
    message: &str,
    title: &str,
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
    if let Some(Step::Failed { detail, .. }) = stage(ctx, &temp, &chosen).await? {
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
    let index_commit = match must(ctx, &ctx.runner, &args, title).await? {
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
    Ok(match must(ctx, &ctx.runner, &args, title).await? {
        Ok(out) => Ok(out.text().trim().to_owned()),
        Err(step) => Err(step),
    })
}

/// Puts the files of `entries` back as HEAD has them, in the working tree and the staging
/// area, each by its own name: one HEAD has is written again from it, one it does not have
/// (a new file, a rename's new name) is removed, with the folders that leaves empty. git's
/// output when a step fails.
async fn clear(ctx: &OpCtx<'_>, entries: &[FileEntry]) -> Result<Option<(Vec<String>, GitOutput)>> {
    let names = names(entries);
    let committed = in_head(ctx, &names).await?;
    let has: BTreeSet<&str> = committed.iter().map(|(_, _, path)| path.as_str()).collect();
    let gone: Vec<&str> = names.iter().copied().filter(|n| !has.contains(n)).collect();
    if let Some(failed) = update_index(ctx, &ctx.runner, &["--force-remove"], &gone).await? {
        return Ok(Some(failed));
    }
    for name in &gone {
        let file = ctx.cwd.join(name);
        if std::fs::symlink_metadata(&file).is_ok_and(|m| !m.is_dir()) {
            let _ = std::fs::remove_file(&file);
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
            return Ok(Some((args.iter().map(|a| (*a).to_owned()).collect(), out)));
        }
    }
    let restored: Vec<&str> = committed.iter().map(|(_, _, path)| path.as_str()).collect();
    for chunk in path_chunks(&restored) {
        let mut args = vec!["checkout-index", "--force", "--"];
        args.extend_from_slice(chunk);
        let out = ctx.git(&args).await?;
        if out.code != 0 {
            return Ok(Some((args.iter().map(|a| (*a).to_owned()).collect(), out)));
        }
    }
    Ok(None)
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
    let kept = match keep(ctx, &entries, message, title).await? {
        Ok(kept) => kept,
        Err(step) => return Ok(Err(step)),
    };
    // Nothing of them differs from HEAD after all (a file touched, not changed).
    let same = ctx
        .read(&["diff-tree", "--quiet", "HEAD", kept.as_str(), "--"])
        .await?;
    if same.code == 0 {
        return Ok(Ok(None));
    }
    if let Some((args, out)) = clear(ctx, &entries).await? {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let detail = output(&out);
        let why = recognised(&args, &detail)
            .map(|known| note_of(&known).to_owned())
            .or_else(|| telling_line(&detail))
            .unwrap_or_else(|| "git failed.".to_owned());
        let saved = format!("--message=On {}: {message}", branch_or_none(ctx).await?);
        let stored = ctx
            .git(&["stash", "store", saved.as_str(), kept.as_str()])
            .await?;
        let note = if stored.code == 0 {
            format!(
                "{} Some of the files may be back as the last commit has them; all their                  changes are kept as the newest stash.",
                crate::notice::as_sentence(&why)
            )
        } else {
            crate::notice::as_sentence(&why)
        };
        return Ok(Err(Step::Failed {
            message: said("The files could not all be put back", note),
            detail,
            hints: Vec::new(),
        }));
    }
    Ok(Ok(Some(SetAside {
        kept,
        count: entries.len(),
    })))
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
pub(crate) async fn discard(ctx: &OpCtx<'_>, paths: &[String]) -> Result<Step> {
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

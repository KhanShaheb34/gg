//! Edits of the history of the branch checked out (a commit's message, two commits made
//! one, two commits swapped), and taking an operation back (`undo`).
//!
//! An edit never checks anything out and never stops half way: the commits from the one
//! edited up to HEAD are made again in the object database (`commit-tree`: the same trees,
//! authors, author dates and messages, on their new parents), and only then is the branch
//! moved to the new tip, in one step that fails if it moved meanwhile. The tip's tree is the
//! same before and after, so the working tree and the staging area are not touched and
//! uncommitted changes stay exactly as they are. That is possible only where every commit
//! from the edited one to HEAD has one parent, so an edit is refused when a merge comes
//! after the commit. Swapping two commits needs their changes combined the other way
//! round: `merge-tree` does that without a working tree (git 2.40), and the swap is refused
//! when the two change the same lines.
//!
//! The commits made again are the committer's own (now, by the user), and are signed when
//! `commit.gpgSign` is set; the earlier signatures cannot be kept.

use crate::dto::{Danger, DangerKind, HeadInfo, OpHint, OpRequest, Undo, UndoHow};
use crate::error::{CoreError, ErrorCode, Result};
use crate::git::runner::GitOutput;
use crate::notice::{name, said, telling_line};
use crate::ops::commit::{NO_IDENTITY, SIGNING_FAILED, Scratch, output};
use crate::ops::explain::{failed_in_gits_words, file_list, recognised};
use crate::ops::local::{current_branch, head_commit, short};
use crate::ops::{OpCtx, Step};

/// Most commits an edit makes again: one further back is refused (a rebase in a terminal
/// is the tool for that).
const MAX_REMADE: usize = 200;

/// A commit as git stores it, as far as making it again needs.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Raw {
    hash: String,
    tree: String,
    parents: Vec<String>,
    /// The author line's value: `Name <email> <seconds> <zone>`.
    author: String,
    /// The author line is not UTF-8 (a commit in an older encoding): `author` is not its
    /// bytes, so the commit cannot be made again with its author kept exactly.
    author_lossy: bool,
    /// The `encoding` header, if the message is not UTF-8.
    encoding: Option<String>,
    /// The message, byte for byte.
    message: Vec<u8>,
}

/// Parses `git cat-file commit`'s output for commit `hash`.
fn parse_raw(hash: &str, bytes: &[u8]) -> Option<Raw> {
    let split = bytes.windows(2).position(|w| w == b"\n\n");
    let (head, message) = match split {
        Some(at) => (&bytes[..at], &bytes[at + 2..]),
        None => (bytes.strip_suffix(b"\n").unwrap_or(bytes), &b""[..]),
    };
    let (mut tree, mut parents, mut author, mut encoding) = (None, Vec::new(), None, None);
    let mut author_lossy = false;
    for bytes in head.split(|&b| b == b'\n') {
        // A header's further lines (a signature's) start with a space.
        if bytes.first() == Some(&b' ') {
            continue;
        }
        let line = String::from_utf8_lossy(bytes);
        match line.split_once(' ') {
            Some(("tree", v)) => tree = Some(v.to_owned()),
            Some(("parent", v)) => parents.push(v.to_owned()),
            Some(("author", v)) => {
                author_lossy = std::str::from_utf8(bytes).is_err();
                author = Some(v.to_owned());
            }
            Some(("encoding", v)) => encoding = Some(v.to_owned()),
            _ => {}
        }
    }
    Some(Raw {
        hash: hash.to_owned(),
        tree: tree?,
        parents,
        author: author?,
        author_lossy,
        encoding,
        message: message.to_vec(),
    })
}

/// The author line's name, email and date (`@<seconds> <zone>`, as `GIT_AUTHOR_DATE` takes
/// it).
fn author_parts(author: &str) -> Option<(String, String, String)> {
    let open = author.rfind('<')?;
    let close = author.rfind('>')?;
    if close < open {
        return None;
    }
    let name = author[..open].trim().to_owned();
    let email = author[open + 1..close].to_owned();
    let date = author[close + 1..].trim();
    (!date.is_empty()).then(|| (name, email, format!("@{date}")))
}

/// The message as typed, cleaned as a commit's is (`--cleanup=whitespace`): no trailing
/// spaces, no blank lines at the start or the end, runs of blank lines made one, and one
/// newline at the end.
fn cleaned(message: &str) -> String {
    let mut out = String::new();
    let mut blank = false;
    for line in message.lines().map(str::trim_end) {
        if line.is_empty() {
            blank = !out.is_empty();
            continue;
        }
        if blank {
            out.push('\n');
            blank = false;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

async fn read_raw(ctx: &OpCtx<'_>, hash: &str) -> Result<Raw> {
    let out = ctx.read(&["cat-file", "commit", hash]).await?;
    let unreadable = || {
        CoreError::new(
            ErrorCode::GitFailed,
            format!("Could not read commit {}.", short(hash)),
        )
    };
    if out.code != 0 {
        return Err(unreadable().with_detail(out.stderr));
    }
    let raw = parse_raw(hash, &out.stdout).ok_or_else(unreadable)?;
    if raw.author_lossy {
        return Err(CoreError::new(
            ErrorCode::BadRequest,
            format!(
                "Nothing was changed: the author of commit {} is not written in UTF-8, which gg \
                 cannot keep exactly when it makes the commit again. Use git rebase in a \
                 terminal for this edit.",
                short(hash)
            ),
        ));
    }
    Ok(raw)
}

/// The commit edited and the commits after it up to HEAD (oldest first), which are made
/// again on it.
struct Chain {
    /// The branch checked out (`None`: a detached HEAD): the one that is moved.
    branch: Option<String>,
    /// HEAD's commit.
    head: String,
    target: Raw,
    after: Vec<Raw>,
}

/// A refusal: nothing ran.
fn refused(title: &str, why: impl AsRef<str>) -> Step {
    Step::Failed {
        message: said(title, why),
        detail: String::new(),
        hints: Vec::new(),
    }
}

/// The chain from commit `target` to HEAD, or why `target` cannot be edited: HEAD is not
/// where the request was checked against (`seen`: another git moved it since), it is not a
/// commit of the branch checked out, a merge comes after it, or it is too far back.
async fn chain(
    ctx: &OpCtx<'_>,
    seen: &HeadInfo,
    target: &str,
    title: &str,
) -> Result<std::result::Result<Chain, Step>> {
    let Some(head) = head_commit(ctx).await? else {
        return Ok(Err(refused(title, "There is no commit yet.")));
    };
    let branch = current_branch(ctx).await?;
    // Only the branch the request was checked on is edited.
    if branch != seen.branch || seen.hash.as_deref() != Some(head.as_str()) {
        return Ok(Err(refused(
            title,
            "HEAD moved while gg was getting ready. Look again, then try once more.",
        )));
    }
    let on = match &branch {
        Some(branch) => name(branch),
        None => "the detached HEAD".to_owned(),
    };
    let inside = ctx
        .read(&["merge-base", "--is-ancestor", target, &head])
        .await?;
    if inside.code != 0 {
        return Ok(Err(refused(
            title,
            format!(
                "{} is not a commit of {on}: history is edited on the branch checked out.",
                name(short(target))
            ),
        )));
    }
    let range = format!("{target}..{head}");
    let limit = format!("--max-count={}", MAX_REMADE + 1);
    let out = ctx
        .read(&[
            "rev-list",
            "--first-parent",
            "--parents",
            limit.as_str(),
            range.as_str(),
            "--",
        ])
        .await?;
    if out.code != 0 {
        return Err(
            CoreError::new(ErrorCode::GitFailed, "Could not read the commits.")
                .with_detail(out.stderr),
        );
    }
    let text = out.text();
    // Newest first: each line is the commit, then its parents.
    let listed: Vec<Vec<&str>> = text
        .lines()
        .map(|l| l.split(' ').collect())
        .filter(|l: &Vec<&str>| !l.is_empty() && !l[0].is_empty())
        .collect();
    if let Some(merge) = listed.iter().find(|l| l.len() > 2) {
        return Ok(Err(refused(
            title,
            format!(
                "A merge ({}) comes after {}. History is edited only above the last merge.",
                name(short(merge[0])),
                name(short(target))
            ),
        )));
    }
    if listed.len() > MAX_REMADE {
        return Ok(Err(refused(
            title,
            format!(
                "{} is more than {MAX_REMADE} commits back. Use git rebase in a terminal for \
                 an edit that far back.",
                name(short(target))
            ),
        )));
    }
    // A chain: each commit's parent is the one listed after it, and the oldest's is `target`.
    let linked = listed
        .iter()
        .enumerate()
        .all(|(i, l)| l.get(1).copied() == Some(listed.get(i + 1).map_or(target, |next| next[0])));
    if !linked {
        return Ok(Err(refused(
            title,
            format!(
                "A merge comes after {}. History is edited only above the last merge.",
                name(short(target))
            ),
        )));
    }
    let mut after = Vec::with_capacity(listed.len());
    for line in listed.iter().rev() {
        after.push(read_raw(ctx, line[0]).await?);
    }
    Ok(Ok(Chain {
        branch,
        head,
        target: read_raw(ctx, target).await?,
        after,
    }))
}

/// What is needed to make commits: where their messages are written, and whether they are
/// signed.
struct Maker {
    scratch: Scratch,
    sign: bool,
}

impl Maker {
    async fn new(ctx: &OpCtx<'_>) -> Result<Self> {
        let sign = ctx
            .read(&["config", "--type=bool", "--get", "commit.gpgSign"])
            .await?;
        Ok(Self {
            scratch: Scratch::new(ctx).await?,
            sign: sign.code == 0 && sign.text().trim() == "true",
        })
    }

    /// Makes a commit of `tree` on `parents`, by `author` (an author line's value), with
    /// `message` in `encoding` (UTF-8 without one). Its hash, or git's output when it fails.
    async fn make(
        &self,
        ctx: &OpCtx<'_>,
        tree: &str,
        parents: &[String],
        author: &str,
        encoding: Option<&str>,
        message: &[u8],
    ) -> Result<std::result::Result<String, GitOutput>> {
        let file = self.scratch.file("message", message)?;
        let encoding = format!("i18n.commitEncoding={}", encoding.unwrap_or("UTF-8"));
        let mut args = vec!["-c", encoding.as_str(), "commit-tree"];
        if self.sign {
            args.push("-S");
        }
        for parent in parents {
            args.extend(["-p", parent.as_str()]);
        }
        args.extend(["-F", file.as_str(), tree]);
        let mut runner = ctx.runner.clone();
        if let Some((name, email, date)) = author_parts(author) {
            runner = runner
                .with_env("GIT_AUTHOR_NAME", &name)
                .with_env("GIT_AUTHOR_EMAIL", &email)
                .with_env("GIT_AUTHOR_DATE", &date);
        }
        let out = runner
            .run_unchecked(&ctx.cwd, &args, crate::git::runner::CmdKind::Write)
            .await?;
        if out.code != 0 {
            return Ok(Err(out));
        }
        let hash = out.text().trim().to_owned();
        Ok(if hash.is_empty() { Err(out) } else { Ok(hash) })
    }

    /// Makes `commits` again, in order, the first on `onto` and each next on the one before.
    /// The last one made (`onto` when there are none).
    async fn remake(
        &self,
        ctx: &OpCtx<'_>,
        commits: &[Raw],
        onto: String,
    ) -> Result<std::result::Result<String, GitOutput>> {
        let mut tip = onto;
        for (n, commit) in commits.iter().enumerate() {
            if commits.len() > 20 && n % 20 == 0 {
                ctx.step(&format!("Commit {} of {}", n + 1, commits.len()));
            }
            match self
                .make(
                    ctx,
                    &commit.tree,
                    &[tip],
                    &commit.author,
                    commit.encoding.as_deref(),
                    &commit.message,
                )
                .await?
            {
                Ok(made) => tip = made,
                Err(out) => return Ok(Err(out)),
            }
        }
        Ok(Ok(tip))
    }
}

/// The failed step for a commit that could not be made: nothing was changed.
fn not_made(title: &str, out: &GitOutput) -> Step {
    let detail = output(out);
    let has = |needle: &str| detail.contains(needle);
    let message = if has("Please tell me who you are")
        || has("unable to auto-detect email address")
        || has("unable to auto-detect name")
        || has("empty ident name")
    {
        said(title, crate::notice::note_of(NO_IDENTITY))
    } else if has("gpg failed to sign the data") || has("failed to sign commit object") {
        said(title, crate::notice::note_of(SIGNING_FAILED))
    } else {
        recognised(&["commit-tree"], &detail).unwrap_or_else(|| {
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

/// Moves the branch the chain was read on (the detached HEAD without one) from its tip to
/// `new`, with `what` in the reflog; the step when it cannot (it moved meanwhile). The
/// branch is named, not HEAD: a checkout of another branch at the same commit in between
/// does not get that branch moved instead. Once moved, a Stop no longer replaces the
/// outcome (it carries the Undo).
async fn move_head(
    ctx: &OpCtx<'_>,
    chain: &Chain,
    new: &str,
    what: &str,
    title: &str,
) -> Result<Option<Step>> {
    let reflog = format!("gg: {what}");
    let full = chain.branch.as_ref().map(|b| format!("refs/heads/{b}"));
    let mut args = vec!["update-ref", "-m", reflog.as_str()];
    match &full {
        Some(full) => args.push(full.as_str()),
        None => args.extend(["--no-deref", "HEAD"]),
    }
    args.extend([new, chain.head.as_str()]);
    let out = ctx.git(&args).await;
    // git ended (a Stop) as it finished: where the branch is says whether it moved, read
    // past the Stop (which would refuse the read).
    let moved = match &out {
        Ok(out) if out.code == 0 => true,
        _ => {
            let at = full.as_deref().unwrap_or("HEAD");
            let now = ctx
                .read_unstopped(&["rev-parse", "--verify", "--quiet", at])
                .await;
            now.is_ok_and(|now| now.code == 0 && now.text().trim() == new)
        }
    };
    if moved {
        ctx.keep_outcome_when_stopped();
        return Ok(None);
    }
    let out = out?;
    let detail = output(&out);
    Ok(Some(Step::Failed {
        message: recognised(&args, &detail).unwrap_or_else(|| {
            said(
                title,
                "The branch moved while gg was getting ready. Look again, then try once more.",
            )
        }),
        detail,
        hints: Vec::new(),
    }))
}

/// The done step of an edit that moved `chain`'s branch from its tip to `new`: `message`,
/// and its Undo.
fn edited(message: String, chain: &Chain, new: &str) -> Step {
    Step::DoneWith {
        message,
        detail: None,
        hints: vec![OpHint::Undo {
            undo: Undo::Head {
                before: chain.head.clone(),
                after: new.to_owned(),
                how: UndoHow::Soft,
                branch: chain.branch.clone(),
            },
        }],
    }
}

/// "on main", "on the detached HEAD".
fn on_branch(branch: Option<&str>) -> String {
    match branch {
        Some(branch) => format!("on {}", name(branch)),
        None => "on the detached HEAD".to_owned(),
    }
}

/// Checks a new message without git: not blank.
pub(crate) fn check_message(message: &str) -> Result<()> {
    if cleaned(message).is_empty() {
        return Err(CoreError::new(
            ErrorCode::BadRequest,
            "A commit needs a message.",
        ));
    }
    Ok(())
}

/// Gives commit `hash` the message `message` (see the module comment).
pub(crate) async fn edit_message(
    ctx: &OpCtx<'_>,
    seen: &HeadInfo,
    hash: &str,
    message: &str,
) -> Result<Step> {
    const TITLE: &str = "The message was not changed";
    let chain = match chain(ctx, seen, hash, TITLE).await? {
        Ok(chain) => chain,
        Err(step) => return Ok(step),
    };
    let message = cleaned(message);
    if message.as_bytes() == chain.target.message.as_slice() {
        return Err(CoreError::new(
            ErrorCode::NothingToDo,
            "Nothing to change: the message is the same.",
        ));
    }
    let maker = Maker::new(ctx).await?;
    let target = &chain.target;
    let made = maker
        .make(
            ctx,
            &target.tree,
            &target.parents,
            &target.author,
            None,
            message.as_bytes(),
        )
        .await?;
    let edited_commit = match made {
        Ok(hash) => hash,
        Err(out) => return Ok(not_made(TITLE, &out)),
    };
    let tip = match maker
        .remake(ctx, &chain.after, edited_commit.clone())
        .await?
    {
        Ok(tip) => tip,
        Err(out) => return Ok(not_made(TITLE, &out)),
    };
    let what = format!("edit the message of {}", short(hash));
    if let Some(step) = move_head(ctx, &chain, &tip, &what, TITLE).await? {
        return Ok(step);
    }
    *ctx.committed.lock().unwrap_or_else(|e| e.into_inner()) = Some(edited_commit.clone());
    Ok(edited(
        said(
            "Changed the message",
            format!(
                "{} {}",
                name(short(&edited_commit)),
                on_branch(chain.branch.as_deref())
            ),
        ),
        &chain,
        &tip,
    ))
}

/// Makes commit `hash` and the commit before it one, with `message` (see the module
/// comment).
pub(crate) async fn squash(
    ctx: &OpCtx<'_>,
    seen: &HeadInfo,
    hash: &str,
    message: &str,
) -> Result<Step> {
    const TITLE: &str = "Nothing was squashed";
    let chain = match chain(ctx, seen, hash, TITLE).await? {
        Ok(chain) => chain,
        Err(step) => return Ok(step),
    };
    let target = &chain.target;
    let [before] = target.parents.as_slice() else {
        return Ok(refused(
            TITLE,
            if target.parents.is_empty() {
                format!(
                    "{} is the first commit: there is none before it.",
                    name(short(hash))
                )
            } else {
                format!(
                    "{} is a merge, which cannot be squashed.",
                    name(short(hash))
                )
            },
        ));
    };
    let before = read_raw(ctx, before).await?;
    if before.parents.len() > 1 {
        return Ok(refused(
            TITLE,
            format!(
                "The commit before it ({}) is a merge, which cannot be squashed into.",
                name(short(&before.hash))
            ),
        ));
    }
    let maker = Maker::new(ctx).await?;
    let message = cleaned(message);
    let made = maker
        .make(
            ctx,
            &target.tree,
            &before.parents,
            &before.author,
            None,
            message.as_bytes(),
        )
        .await?;
    let one = match made {
        Ok(hash) => hash,
        Err(out) => return Ok(not_made(TITLE, &out)),
    };
    let tip = match maker.remake(ctx, &chain.after, one.clone()).await? {
        Ok(tip) => tip,
        Err(out) => return Ok(not_made(TITLE, &out)),
    };
    let what = format!("squash {} into {}", short(hash), short(&before.hash));
    if let Some(step) = move_head(ctx, &chain, &tip, &what, TITLE).await? {
        return Ok(step);
    }
    *ctx.committed.lock().unwrap_or_else(|e| e.into_inner()) = Some(one.clone());
    Ok(edited(
        said(
            "Squashed 2 commits into one",
            format!(
                "{} {}",
                name(short(&one)),
                on_branch(chain.branch.as_deref())
            ),
        ),
        &chain,
        &tip,
    ))
}

/// The oldest git whose `merge-tree` combines changes on a base it is given.
const MERGE_TREE_GIT: (u32, u32) = (2, 40);

/// Swaps commit `hash` with the commit after it (`up`) or before it (see the module
/// comment).
pub(crate) async fn move_commit(
    ctx: &OpCtx<'_>,
    seen: &HeadInfo,
    hash: &str,
    up: bool,
) -> Result<Step> {
    const TITLE: &str = "The commit was not moved";
    if let Some(version) = ctx.runner.version()
        && version < MERGE_TREE_GIT
    {
        return Ok(refused(
            TITLE,
            format!(
                "Moving a commit needs git {}.{} or newer; this is git {}.{}.",
                MERGE_TREE_GIT.0, MERGE_TREE_GIT.1, version.0, version.1
            ),
        ));
    }
    let chain = match chain(ctx, seen, hash, TITLE).await? {
        Ok(chain) => chain,
        Err(step) => return Ok(step),
    };
    // `older` and `newer`: the two that swap; `rest`: the commits after them.
    let (older, newer, rest) = if up {
        let Some((newer, rest)) = chain.after.split_first() else {
            return Ok(refused(
                TITLE,
                format!(
                    "{} is the newest commit: there is none after it.",
                    name(short(hash))
                ),
            ));
        };
        (chain.target.clone(), newer.clone(), rest)
    } else {
        let [before] = chain.target.parents.as_slice() else {
            return Ok(refused(
                TITLE,
                if chain.target.parents.is_empty() {
                    format!(
                        "{} is the first commit: there is none before it.",
                        name(short(hash))
                    )
                } else {
                    format!("{} is a merge, which cannot be moved.", name(short(hash)))
                },
            ));
        };
        (
            read_raw(ctx, before).await?,
            chain.target.clone(),
            chain.after.as_slice(),
        )
    };
    if let Some(merge) = [&older, &newer].into_iter().find(|c| c.parents.len() > 1) {
        return Ok(refused(
            TITLE,
            format!(
                "{} is a merge, which cannot be moved.",
                name(short(&merge.hash))
            ),
        ));
    }
    let [base] = older.parents.as_slice() else {
        return Ok(refused(
            TITLE,
            format!(
                "{} is the first commit, which stays first.",
                name(short(&older.hash))
            ),
        ));
    };
    // The newer one's change alone, on the older one's parent.
    let merge_base = format!("--merge-base={}", older.hash);
    let args = [
        "merge-tree",
        "--write-tree",
        "--name-only",
        "--no-messages",
        merge_base.as_str(),
        base.as_str(),
        newer.hash.as_str(),
    ];
    let out = ctx.git(&args).await?;
    let text = out.text();
    let mut lines = text.lines();
    let tree = lines.next().unwrap_or("").trim().to_owned();
    if out.code == 1 {
        let files: Vec<&str> = lines.filter(|l| !l.is_empty()).collect();
        let which = if files.is_empty() {
            "the same lines".to_owned()
        } else {
            format!("the same lines of {}", file_list(&files))
        };
        return Ok(refused(
            TITLE,
            format!(
                "{} and {} change {which}, so one cannot go before the other.",
                name(short(&older.hash)),
                name(short(&newer.hash))
            ),
        ));
    }
    if out.code != 0 || tree.is_empty() {
        let detail = output(&out);
        return Ok(Step::Failed {
            message: failed_in_gits_words(&args, out.code, &detail),
            detail,
            hints: Vec::new(),
        });
    }
    // One of them takes back what the other did (a revert of it): swapped, each would be a
    // commit that changes nothing.
    let base_tree = format!("{base}^{{tree}}");
    let base_tree = ctx
        .read(&["rev-parse", "--verify", "--quiet", base_tree.as_str()])
        .await?;
    if tree == newer.tree || (base_tree.code == 0 && base_tree.text().trim() == tree) {
        return Ok(refused(
            TITLE,
            format!(
                "{} undoes changes of {}, so one cannot go before the other.",
                name(short(&newer.hash)),
                name(short(&older.hash))
            ),
        ));
    }
    let maker = Maker::new(ctx).await?;
    let first = match maker
        .make(
            ctx,
            &tree,
            std::slice::from_ref(base),
            &newer.author,
            newer.encoding.as_deref(),
            &newer.message,
        )
        .await?
    {
        Ok(hash) => hash,
        Err(out) => return Ok(not_made(TITLE, &out)),
    };
    // Both changes together are what they were: the newer one's tree.
    let second = match maker
        .make(
            ctx,
            &newer.tree,
            std::slice::from_ref(&first),
            &older.author,
            older.encoding.as_deref(),
            &older.message,
        )
        .await?
    {
        Ok(hash) => hash,
        Err(out) => return Ok(not_made(TITLE, &out)),
    };
    let tip = match maker.remake(ctx, rest, second.clone()).await? {
        Ok(tip) => tip,
        Err(out) => return Ok(not_made(TITLE, &out)),
    };
    let what = format!("move {} {}", short(hash), if up { "up" } else { "down" });
    if let Some(step) = move_head(ctx, &chain, &tip, &what, TITLE).await? {
        return Ok(step);
    }
    let moved = if up { &second } else { &first };
    *ctx.committed.lock().unwrap_or_else(|e| e.into_inner()) = Some(moved.clone());
    Ok(edited(
        said(
            format!("Moved the commit {}", if up { "up" } else { "down" }),
            format!(
                "{} {}",
                name(short(moved)),
                on_branch(chain.branch.as_deref())
            ),
        ),
        &chain,
        &tip,
    ))
}

/// The oldest commit `request` makes again, if it edits history: the one a remote must not
/// have without the user knowing.
async fn oldest_remade(ctx: &OpCtx<'_>, request: &OpRequest) -> Result<Option<String>> {
    let parent_of = |hash: &str| {
        let rev = format!("{hash}^");
        async move {
            let out = ctx
                .read(&["rev-parse", "--verify", "--quiet", rev.as_str()])
                .await?;
            Ok::<_, CoreError>((out.code == 0).then(|| out.text().trim().to_owned()))
        }
    };
    Ok(match request {
        OpRequest::Commit { amend: true, .. } => head_commit(ctx).await?,
        OpRequest::EditMessage { hash, .. } | OpRequest::MoveCommit { hash, up: true, .. } => {
            Some(hash.clone())
        }
        OpRequest::SquashCommit { hash, .. }
        | OpRequest::MoveCommit {
            hash, up: false, ..
        } => parent_of(hash).await?,
        _ => None,
    })
}

/// `rewrite_pushed` when a remote branch has the oldest commit `request` would make again:
/// the branch then needs a force push, and whoever has the commit has to catch up.
pub(crate) async fn pushed(ctx: &OpCtx<'_>, request: &OpRequest) -> Result<Option<Danger>> {
    let Some(oldest) = oldest_remade(ctx, request).await? else {
        return Ok(None);
    };
    let out = ctx
        .read(&[
            "for-each-ref",
            "--format=%(refname)%00%(symref)",
            "--contains",
            oldest.as_str(),
            "refs/remotes",
        ])
        .await?;
    let text = out.text();
    let Some(remote) = text
        .lines()
        // A remote's HEAD points at one of its branches (a symbolic ref): not a branch. (No
        // count is given to git: it would count those too.)
        .filter_map(|l| l.trim().split_once('\0'))
        .filter(|(_, symref)| symref.is_empty())
        .find_map(|(full, _)| full.strip_prefix("refs/remotes/"))
    else {
        return Ok(None);
    };
    let head = head_commit(ctx).await?.unwrap_or_default();
    Ok(Some(Danger {
        kind: DangerKind::RewritePushed,
        message: format!(
            "Commit {} is already on {remote}. Changing it changes history others may have: \
             the branch then needs a force push, and anyone who pulled it has to catch up.",
            short(&oldest)
        ),
        detail: None,
        token: Some(format!("{head}\n{remote}")),
    }))
}

/// Checks an undo without git: full hashes, a branch name that is one.
pub(crate) fn check_undo(undo: &Undo) -> Result<()> {
    match undo {
        Undo::Head {
            before,
            after,
            branch,
            ..
        } => {
            if let Some(branch) = branch {
                crate::git::names::check_branch_name(branch)?;
            }
            crate::ops::check_full_hash(before)?;
            crate::ops::check_full_hash(after)
        }
        Undo::Branch {
            name,
            hash,
            upstream,
        } => {
            crate::git::names::check_branch_name(name)?;
            if let Some(upstream) = upstream {
                crate::git::names::check_branch_name(upstream)?;
            }
            crate::ops::check_full_hash(hash)
        }
        Undo::Stash { hash, .. } => crate::ops::check_full_hash(hash),
        Undo::Discard { kept } => crate::ops::check_full_hash(kept),
    }
}

/// The title of `undo`.
pub(crate) fn undo_title(undo: &Undo) -> String {
    match undo {
        Undo::Head { before, .. } => format!("Undo: back to {}", short(before)),
        Undo::Branch { name, .. } => format!("Undo: restore branch {name}"),
        Undo::Stash { .. } => "Undo: restore the stash".to_owned(),
        Undo::Discard { .. } => "Undo: put the discarded changes back".to_owned(),
    }
}

const NOT_UNDONE: &str = "Nothing was undone";

/// Takes back what an operation did, as `undo` describes it.
pub(crate) async fn undo(ctx: &OpCtx<'_>, undo: &Undo) -> Result<Step> {
    match undo {
        Undo::Head {
            before,
            after,
            how,
            branch,
        } => {
            // What was done was done to one branch (or a detached HEAD): only that is put back.
            let now = current_branch(ctx).await?;
            if now != *branch {
                return Ok(refused(
                    NOT_UNDONE,
                    match branch {
                        Some(branch) => format!(
                            "That was done on {}, which is not checked out now.",
                            name(branch)
                        ),
                        None => "That was done on a detached HEAD, and a branch is checked out \
                                 now."
                            .to_owned(),
                    },
                ));
            }
            if head_commit(ctx).await?.as_deref() != Some(after.as_str()) {
                return Ok(refused(
                    NOT_UNDONE,
                    "The branch has moved since, so there is nothing left to take back.",
                ));
            }
            let failed = match how {
                UndoHow::Soft | UndoHow::Mixed => {
                    let flag = if *how == UndoHow::Soft {
                        "--soft"
                    } else {
                        "--mixed"
                    };
                    // No `--end-of-options`: the commit is a full hash, and older git refuses
                    // the marker here.
                    let args = ["reset", flag, before.as_str(), "--"];
                    let out = ctx.git(&args).await?;
                    (out.code != 0).then(|| undo_failed(&args, &out))
                }
                UndoHow::Keep => back_with_files(ctx, before, after).await?,
            };
            if let Some(step) = failed {
                return Ok(step);
            }
            Ok(Step::Done(said(
                "Undone",
                format!(
                    "Back at {} {}.",
                    name(short(before)),
                    on_branch(branch.as_deref())
                ),
            )))
        }
        Undo::Branch {
            name: branch,
            hash,
            upstream,
        } => {
            let args = ["branch", "--no-track", "--", branch.as_str(), hash.as_str()];
            let out = ctx.git(&args).await?;
            if out.code != 0 {
                return Ok(undo_failed(&args, &out));
            }
            // The remote branch it followed may be gone by now: the branch stays restored.
            let mut tracking = String::new();
            if let Some(upstream) = upstream {
                let set = format!("--set-upstream-to={upstream}");
                let out = ctx
                    .git(&["branch", "--quiet", set.as_str(), "--", branch.as_str()])
                    .await?;
                if out.code != 0 {
                    tracking = format!(
                        " It no longer follows {}: that remote branch is gone.",
                        name(upstream)
                    );
                }
            }
            Ok(Step::Done(said(
                format!("Restored branch {}", name(branch)),
                format!("At {}.{tracking}", name(short(hash))),
            )))
        }
        Undo::Stash { hash, message } => {
            let message = format!("--message={message}");
            let args = ["stash", "store", message.as_str(), hash.as_str()];
            let out = ctx.git(&args).await?;
            if out.code != 0 {
                return Ok(undo_failed(&args, &out));
            }
            Ok(Step::Done(said(
                "Restored the stash",
                format!("As {}.", name("stash@{0}")),
            )))
        }
        Undo::Discard { kept } => {
            let args = ["stash", "apply", kept.as_str()];
            let out = ctx.git(&args).await?;
            if out.code != 0 {
                // The files changed since in the same places: git put the changes back as
                // far as it could and marked the rest, which is not "nothing".
                let detail = output(&out);
                if detail.lines().any(|l| l.starts_with("CONFLICT")) {
                    return Ok(Step::Failed {
                        message: said(
                            "The changes came back with conflicts",
                            "The files changed since in the same places. Resolve the conflicts \
                             in your editor; nothing else was changed.",
                        ),
                        detail,
                        hints: Vec::new(),
                    });
                }
                return Ok(undo_failed(&args, &out));
            }
            Ok(Step::Done(said(
                "Put the changes back",
                "They are in the working tree again.",
            )))
        }
    }
}

/// Puts the branch checked out, at `after`, back at `before` with its files, as a checkout
/// moves between two commits: files that differ between the two follow, uncommitted changes
/// elsewhere stay as they are, staged or not, and it is refused where they are in the way.
/// (`reset --keep` does the same to the files but takes everything staged out of the staging
/// area, and with it a staged version of a file that was edited again since.) The failed
/// step when it cannot.
async fn back_with_files(ctx: &OpCtx<'_>, before: &str, after: &str) -> Result<Option<Step>> {
    // Which files are unchanged is read afresh first; what it prints is not a failure.
    ctx.git(&["update-index", "-q", "--refresh"]).await?;
    // git takes an ignored file where `before` has one for its own: it would be lost.
    let ignored = match ignored_in_the_way(ctx, before, after).await? {
        Ok(ignored) => ignored,
        // Not known to be safe: nothing is moved.
        Err(failed) => return Ok(Some(failed)),
    };
    if !ignored.is_empty() {
        let named: Vec<&str> = ignored.iter().map(String::as_str).collect();
        return Ok(Some(refused(
            NOT_UNDONE,
            format!(
                "{} would replace your ignored {} of the same name. Move {} first.",
                name(short(before)),
                if named.len() == 1 { "file" } else { "files" },
                file_list(&named)
            ),
        )));
    }
    let args = ["read-tree", "-m", "-u", after, before];
    let out = match ctx.git(&args).await {
        Ok(out) => out,
        // Ended (a Stop) or not started: only a Stop part way through moved anything.
        Err(e) if !moved_some(ctx, after).await => return Err(e),
        Err(e) => {
            ctx.keep_outcome_when_stopped();
            return Ok(Some(Step::Failed {
                message: part_way(before, after),
                detail: e.detail.unwrap_or_default(),
                hints: Vec::new(),
            }));
        }
    };
    if out.code != 0 {
        let detail = output(&out);
        let files = in_the_way(&detail);
        let message = if !files.is_empty() {
            let named: Vec<&str> = files.iter().map(String::as_str).collect();
            said(
                NOT_UNDONE,
                format!(
                    "Your uncommitted changes to {} are in the way. Commit, stash or discard \
                     them first.",
                    file_list(&named)
                ),
            )
        } else if moved_some(ctx, after).await {
            // git stopped part way (a filter failed): some files may have moved already.
            ctx.keep_outcome_when_stopped();
            part_way(before, after)
        } else {
            recognised(&args, &detail).unwrap_or_else(|| {
                said(
                    NOT_UNDONE,
                    telling_line(&detail).unwrap_or_else(|| "git failed.".to_owned()),
                )
            })
        };
        return Ok(Some(Step::Failed {
            message,
            detail,
            hints: Vec::new(),
        }));
    }
    // The files have moved: the branch follows even past a Stop, and the outcome says what
    // took effect whatever happens next.
    ctx.keep_outcome_when_stopped();
    let args = ["update-ref", "-m", "gg: undo", "HEAD", before, after];
    let moved = ctx.git_unstopped(&args).await;
    let mut step = match &moved {
        Ok(out) if out.code == 0 => return Ok(None),
        Ok(out) => undo_failed(&args, out),
        // git could not be started.
        Err(e) => Step::Failed {
            message: said(NOT_UNDONE, crate::notice::as_sentence(&e.message)),
            detail: e.detail.clone().unwrap_or_default(),
            hints: Vec::new(),
        },
    };
    // The branch did not move (a hook refused it): the files go back to where it is.
    let back = ctx
        .git_unstopped(&["read-tree", "-m", "-u", before, after])
        .await;
    if !back.is_ok_and(|b| b.code == 0)
        && let Step::Failed { message, .. } = &mut step
    {
        *message = said(
            NOT_UNDONE,
            format!(
                "The branch could not be moved, and the files are already as {} has them, \
                 while the branch is still at {}. Look at the Commit tab before going on.",
                name(short(before)),
                name(short(after))
            ),
        );
    }
    Ok(Some(step))
}

/// The files `before` has that `after` does not, where an ignored file of the same name is
/// on the disk; the failed step when git cannot tell.
async fn ignored_in_the_way(
    ctx: &OpCtx<'_>,
    before: &str,
    after: &str,
) -> Result<std::result::Result<Vec<String>, Step>> {
    let args = [
        "diff",
        "--name-only",
        "-z",
        "--no-renames",
        "--no-ext-diff",
        "--diff-filter=A",
        after,
        before,
        "--",
    ];
    let out = ctx.read(&args).await?;
    if out.code != 0 {
        return Ok(Err(undo_failed(&args, &out)));
    }
    let text = out.text();
    let added: Vec<String> = text
        .split('\0')
        .filter(|p| !p.is_empty())
        .filter(|p| std::fs::symlink_metadata(ctx.cwd.join(p)).is_ok())
        .map(str::to_owned)
        .collect();
    if added.is_empty() {
        return Ok(Ok(added));
    }
    // Of those on the disk, the ones git ignores (one git does not ignore it refuses itself).
    // Each name as it is, never a pattern.
    let mut args = vec![
        "--literal-pathspecs",
        "ls-files",
        "-z",
        "--others",
        "--ignored",
        "--exclude-standard",
        "--",
    ];
    args.extend(added.iter().map(String::as_str));
    let out = ctx.read(&args).await?;
    if out.code != 0 {
        return Ok(Err(undo_failed(&args, &out)));
    }
    Ok(Ok(out
        .text()
        .split('\0')
        .filter(|p| !p.is_empty())
        .map(crate::notice::path)
        .collect()))
}

/// The message of an undo from `after` back to `before` that stopped part way.
fn part_way(before: &str, after: &str) -> String {
    said(
        "The undo stopped part way",
        format!(
            "Some files may already be as {} has them, while the branch is still at {}. Look \
             at the Commit tab before going on.",
            name(short(before)),
            name(short(after))
        ),
    )
}

/// Whether the staging area is no longer as commit `at` has it (a move that stopped part way).
async fn moved_some(ctx: &OpCtx<'_>, at: &str) -> bool {
    ctx.read_unstopped(&["diff-index", "--cached", "--quiet", at, "--"])
        .await
        .is_ok_and(|out| out.code == 1)
}

/// The files `read-tree -m -u` names as in the way of the move, in its output `detail`
/// ("error: Entry 'a.txt' not uptodate. Cannot merge.", "error: Untracked working tree file
/// 'b' would be overwritten by merge.").
fn in_the_way(detail: &str) -> Vec<String> {
    let mut files: Vec<String> = Vec::new();
    for line in detail.lines() {
        let rest = line.trim().trim_start_matches("error: ");
        let Some(rest) = rest
            .strip_prefix("Entry '")
            .or_else(|| rest.strip_prefix("Untracked working tree file '"))
        else {
            continue;
        };
        let end = [
            "' not uptodate",
            "' would be overwritten",
            "' would be removed",
        ]
        .iter()
        .find_map(|tail| rest.find(tail));
        if let Some(end) = end {
            let file = crate::notice::path(&rest[..end]);
            if !files.contains(&file) {
                files.push(file);
            }
        }
    }
    files
}

fn undo_failed(args: &[&str], out: &GitOutput) -> Step {
    let detail = output(out);
    Step::Failed {
        message: recognised(args, &detail).unwrap_or_else(|| {
            said(
                NOT_UNDONE,
                telling_line(&detail).unwrap_or_else(|| "git failed.".to_owned()),
            )
        }),
        detail,
        hints: Vec::new(),
    }
}

/// What taking `request` back would do, when it moved HEAD on its branch (`branch`; `None`:
/// detached) from `before` to where it is now: for the operations that say nothing of it
/// themselves (a merge, a pull, a rebase, a cherry-pick, a revert, a reset).
pub(crate) fn undo_of_move(
    request: &OpRequest,
    before: &str,
    after: &str,
    branch: Option<&str>,
) -> Option<Undo> {
    use crate::dto::ResetMode;
    let how = match request {
        OpRequest::Merge { .. }
        | OpRequest::Pull { .. }
        | OpRequest::Rebase { .. }
        | OpRequest::CherryPick { .. }
        | OpRequest::Revert { .. } => UndoHow::Keep,
        OpRequest::Reset { mode, .. } => match mode {
            ResetMode::Soft => UndoHow::Soft,
            ResetMode::Mixed => UndoHow::Mixed,
            ResetMode::Hard => UndoHow::Keep,
        },
        _ => return None,
    };
    Some(Undo::Head {
        before: before.to_owned(),
        after: after.to_owned(),
        how,
        branch: branch.map(str::to_owned),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_raw_commit_is_read_with_its_message_byte_for_byte() {
        let bytes =
            b"tree aaaa\nparent bbbb\nparent cccc\nauthor A U Thor <a@b.c> 1700000000 +0600\n\
committer C <c@d.e> 1700000001 +0000\ngpgsig -----BEGIN-----\n line two\n -----END-----\n\
encoding ISO-8859-1\n\nSubject\n\nBody \xe9\n";
        let raw = parse_raw("h", bytes).unwrap();
        assert_eq!(raw.tree, "aaaa");
        assert_eq!(raw.parents, ["bbbb", "cccc"]);
        assert_eq!(raw.author, "A U Thor <a@b.c> 1700000000 +0600");
        assert_eq!(raw.encoding.as_deref(), Some("ISO-8859-1"));
        assert_eq!(raw.message, b"Subject\n\nBody \xe9\n");
    }

    #[test]
    fn a_commit_without_a_message_has_an_empty_one() {
        let raw = parse_raw(
            "h",
            b"tree aaaa\nauthor A <a@b.c> 1 +0000\ncommitter A <a@b.c> 1 +0000\n\n",
        )
        .unwrap();
        assert_eq!(raw.message, b"");
        assert!(raw.parents.is_empty());
    }

    #[test]
    fn the_author_line_gives_name_email_and_date() {
        assert_eq!(
            author_parts("A U Thor <a@b.c> 1700000000 +0600"),
            Some((
                "A U Thor".to_owned(),
                "a@b.c".to_owned(),
                "@1700000000 +0600".to_owned()
            ))
        );
        // A name with angle brackets of its own: the last pair is the email.
        assert_eq!(
            author_parts("A <x> B <a@b.c> 5 -0100").map(|p| p.0),
            Some("A <x> B".to_owned())
        );
        assert_eq!(author_parts("no email 5 +0000"), None);
    }

    #[test]
    fn a_typed_message_is_cleaned_as_a_commits_is() {
        assert_eq!(
            cleaned("\n\n  Subject  \n\n\n\nBody \t\n\n"),
            "  Subject\n\nBody\n"
        );
        assert_eq!(cleaned("# kept\n"), "# kept\n");
        assert_eq!(cleaned(" \n\t\n"), "");
    }

    #[test]
    fn an_author_that_is_not_utf8_is_known_as_one() {
        let mut bytes = b"tree aaaa\nauthor Jos".to_vec();
        bytes.push(0xe9);
        bytes.extend_from_slice(b" <j@b.c> 1 +0000\ncommitter C <c@d.e> 1 +0000\n\nm\n");
        assert!(parse_raw("h", &bytes).unwrap().author_lossy);
        let plain = b"tree aaaa\nauthor Jos\xc3\xa9 <j@b.c> 1 +0000\n\nm\n";
        assert!(!parse_raw("h", plain).unwrap().author_lossy);
    }

    #[test]
    fn the_files_in_the_way_of_going_back_are_read_from_gits_lines() {
        let detail = "error: Entry 'src/a b.txt' not uptodate. Cannot merge.\n\
                      error: Untracked working tree file 'new.txt' would be overwritten by merge.\n\
                      error: Untracked working tree file 'old.txt' would be removed by merge.\n\
                      error: Entry 'src/a b.txt' not uptodate. Cannot merge.\n";
        assert_eq!(in_the_way(detail).len(), 3);
        assert!(in_the_way("fatal: something else\n").is_empty());
    }
}

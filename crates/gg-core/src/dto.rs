//! Types that cross the boundary to the UI. Their JSON shapes are fixed, and mirrored by hand
//! in `src/lib/types.ts`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub use crate::graph::Edge;

/// Which refs the graph shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ViewOptions {
    /// Short names of the branches to show (local or remote); `None` shows all.
    pub branches: Option<Vec<String>>,
    pub show_remotes: bool,
    pub show_tags: bool,
    /// Missing in requests from before stashes were shown: then true.
    #[serde(default = "yes")]
    pub show_stashes: bool,
}

fn yes() -> bool {
    true
}

/// One worktree of the repository, as `git worktree list` reports it, with what the core
/// knows of its state. The state fields are filled in for the snapshot; the reader leaves
/// them empty.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorktreeInfo {
    /// Absolute path as git reports it (symlinks resolved).
    pub path: String,
    /// Checked-out commit; `None` before the first commit (or for a bare main repository).
    pub head: Option<String>,
    /// Short branch name; `None` when detached.
    pub branch: Option<String>,
    /// The main worktree (always listed first).
    pub is_main: bool,
    pub locked: bool,
    /// Git considers it prunable, typically because its directory is gone.
    pub prunable: bool,
    /// The worktree every action runs in.
    pub active: bool,
    /// Its change counts; `None` until read. The active worktree's are the snapshot's
    /// `status`; the others' are read in the background.
    pub status: Option<WorktreeStatus>,
    /// Its branch's upstream and how far apart they are; `None` without one (or detached).
    pub upstream: Option<WorktreeUpstream>,
    /// Commits of its HEAD on no remote-tracking branch (`rev-list --count HEAD --not
    /// --remotes`); `None` while unknown.
    pub unpushed: Option<u32>,
    /// What git is stopped in there, if anything (`None` also while unknown).
    pub in_progress: Option<InProgressKind>,
    /// Why it is locked, when it is and a reason was given.
    pub lock_reason: Option<String>,
    /// Its branch's pull request (filled in by the pull-request tasks; `None` until then).
    pub pr: Option<PullRequest>,
    /// A bare main repository, which has no working tree (not sent to the UI).
    #[serde(skip)]
    pub bare: bool,
}

/// A worktree branch's upstream: its short name, and the commits on each side only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorktreeUpstream {
    pub name: String,
    /// Its remote as configured (`origin`; `.` for a local branch), `None` if not read: the
    /// short name cannot say where the remote's name ends (`up` with `stream/main`, or
    /// `up/stream` with `main`, both `up/stream/main`).
    pub remote: Option<String>,
    /// Its branch on that remote, as configured (`main`).
    pub branch: Option<String>,
    pub ahead: u32,
    pub behind: u32,
}

/// An open pull request of a branch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullRequest {
    pub number: u32,
    pub title: String,
    pub url: String,
    pub state: PullRequestState,
    pub head: String,
    pub base: String,
}

/// Whether a pull request is ready for review or a draft. Serialized lowercase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PullRequestState {
    Open,
    Draft,
}

/// How far the repository's open pull requests are known (`snapshot.prs`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrState {
    pub status: PrStatus,
    /// Why they are not shown (`unavailable`); with `ready`, `failed` says the last reload
    /// failed and what is shown is the list of `loaded_at_ms`.
    pub reason: Option<PrUnavailable>,
    /// When the list shown was loaded, unix milliseconds; `None` before the first.
    pub loaded_at_ms: Option<i64>,
    /// `gh` listed as many as it was asked for (1000): some branches' markers may be missing.
    pub partial: bool,
}

/// Whether the open pull requests are known. Serialized lowercase.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PrStatus {
    /// Not loaded yet (they load with a fetch or a refresh the user asks for).
    #[default]
    Unknown,
    /// Being loaded for the first time (or after they were unavailable).
    Loading,
    Ready,
    Unavailable,
}

/// Why pull requests are not shown. Serialized snake_case.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrUnavailable {
    /// The GitHub CLI (`gh`) is not installed (not on the login `PATH`).
    NoGh,
    /// `gh` is not signed in to the host.
    SignedOut,
    /// The repository's remote is not on GitHub (or there is none).
    NotGithub,
    /// `gh` failed or did not answer in time.
    Failed,
}

/// What `pr_suggest` offers for a new pull request of a branch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrSuggestion {
    pub title: String,
    pub body: String,
    pub base: String,
    /// The remote `base` is on: the base repository, which every `gh` command names; `None`
    /// when the repository has no remote.
    pub base_remote: Option<String>,
    /// The branch's open pull request, asked of `gh` for this branch; `None` when there is
    /// none or it could not be asked.
    pub existing: Option<PullRequest>,
    /// The host's page comparing the branch with `base`, when it can be built.
    pub compare_url: Option<String>,
    /// The base repository, `owner/name`, when the base remote names one.
    pub repo: Option<String>,
    /// The remote `pr_create` pushes the branch to; `None` when that is not clear.
    pub push_remote: Option<String>,
    /// Where it pushes it: `<push remote>/<branch>`.
    pub push_to: Option<String>,
    /// `pr_create` pushes first: the branch's namesake there is missing or behind it.
    pub needs_push: bool,
}

/// Which group of the Pull requests page a pull request is in. Each is in one only: the
/// user's own first, then those waiting for the user's review, then the rest (mentioned or
/// assigned). Serialized snake_case.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InboxGroup {
    /// Opened by the user.
    Mine,
    /// The user's review is requested (directly or through a team).
    Review,
    /// The user is mentioned in it or assigned to it.
    Involved,
}

/// How a pull request's checks stand on its latest commit, as GitHub sums them up.
/// Serialized lowercase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InboxChecks {
    /// No checks (or GitHub did not say).
    None,
    Passing,
    Failing,
    /// Some still run or wait.
    Running,
}

/// What happened on a pull request since the user last looked at it in gg. Serialized
/// lowercase.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InboxActivity {
    /// Nothing new.
    #[default]
    None,
    /// Not opened in gg since it first showed on the page.
    New,
    /// Comments, reviews or (on someone else's) commits since it was last opened in gg.
    Updated,
}

/// One pull request of the Pull requests page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InboxPr {
    /// `host/owner/name#number`, lowercase: what the page and "last seen" know it by.
    pub key: String,
    pub group: InboxGroup,
    /// The GitHub host (`github.com`, or an enterprise host).
    pub host: String,
    /// Its repository's owner and name.
    pub owner: String,
    pub name: String,
    pub number: u32,
    pub title: String,
    /// Its page (`https://` on its host).
    pub url: String,
    pub draft: bool,
    /// Its head and base branches.
    pub head: String,
    pub base: String,
    /// The repository its head branch is in (`owner/name`), when GitHub says (a deleted
    /// fork: none).
    pub head_repo: Option<String>,
    /// Its head branch is in another repository than its base (a fork).
    pub cross: bool,
    /// Who opened it (`None`: a deleted account).
    pub author: Option<String>,
    pub updated_at_ms: Option<i64>,
    pub checks: InboxChecks,
    pub review: ReviewDecision,
    /// The user is mentioned in it, or assigned to it (whatever its group).
    pub mentioned: bool,
    pub assigned: bool,
    pub activity: InboxActivity,
    /// Open, merged or closed, as its details last said (a pinned one may be gone from the
    /// lists).
    #[serde(default)]
    pub state: InboxState,
    /// It conflicts with its base (its details say GitHub cannot merge it as it is).
    #[serde(default)]
    pub conflict: bool,
    /// How many comments it has, counted as GitHub's own list counts them (conversation and
    /// review comments), as its details last said; `None`: not known (not read yet, or kept
    /// from a gg that did not read them).
    #[serde(default)]
    pub comments: Option<u32>,
    /// Its checks, review decision and activity have been read (`pr_inbox_details`); until
    /// then they read as none.
    #[serde(default)]
    pub details: bool,
    /// The user pinned it to the top.
    #[serde(default)]
    pub pinned: bool,
    /// It is in one of the lists now (false: a pinned one no list has any more).
    #[serde(default = "yes")]
    pub listed: bool,
}

/// A pull request's state, as its details say. Serialized lowercase.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InboxState {
    #[default]
    Open,
    Merged,
    Closed,
}

/// How the Pull requests page groups its list. Serialized lowercase.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InboxGroupBy {
    /// Yours, waiting for your review, mentioned or assigned.
    #[default]
    Role,
    /// By repository.
    Repository,
    /// By what needs attention first (failing checks, changes requested, …).
    Status,
}

/// Why a host's pull requests could not be loaded. Serialized snake_case.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InboxProblem {
    /// The GitHub CLI is not installed.
    NoGh,
    /// `gh` is not signed in to the host.
    SignedOut,
    /// GitHub's rate limit was reached.
    RateLimited,
    /// The host could not be reached.
    Offline,
    /// Anything else (`message` says what).
    Failed,
}

/// How one GitHub host's pull requests stand on the page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InboxHost {
    pub host: String,
    /// The account `gh` is signed in with there (its active one), as last answered.
    pub login: Option<String>,
    /// Why the last load failed; the pull requests shown for it are then as of `loadedAtMs`.
    pub problem: Option<InboxProblem>,
    /// That reason in one plain line.
    pub message: Option<String>,
    /// `gh`'s own words, when it said something.
    pub detail: Option<String>,
    /// A group had more pull requests than were read (100 each).
    pub partial: bool,
    /// When its pull requests were last loaded (unix ms); `None`: never.
    pub loaded_at_ms: Option<i64>,
}

/// The Pull requests page: the pull requests of every host, each in its group (the user's,
/// review requested, mentioned or assigned; each group newest first), and how each host
/// stands.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrInbox {
    pub prs: Vec<InboxPr>,
    pub hosts: Vec<InboxHost>,
    /// `gh` was asked for this answer (false: from what gg kept of the last one).
    pub fresh: bool,
    /// The pinned pull requests' keys, in the order they were pinned.
    pub pins: Vec<String>,
    /// How the page groups its list, as the user last chose.
    pub group_by: InboxGroupBy,
    /// Which state of the page this is: it grows with each change, so an answer older than
    /// one already shown can be told and left out.
    pub version: u64,
}

/// One file a pull request changes (`inbox_pr_files`), as the Commit tab's "Committed on
/// branch" lists one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrFile {
    pub path: String,
    /// Its path before, for a rename or a copy.
    pub old_path: Option<String>,
    /// `A`, `M`, `D`, `R`, `C` or `T`.
    pub status: char,
    /// Lines added and removed (`None` both: GitHub gave no count, as for a binary file).
    pub additions: Option<u32>,
    pub deletions: Option<u32>,
    /// Its changed lines as GitHub gives them (the hunks of a unified diff, without the
    /// file's header), which `patch_diff` reads; `None` when GitHub leaves them out (a large
    /// or binary file).
    #[serde(default)]
    pub patch: Option<String>,
}

/// The files a pull request changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrFiles {
    pub files: Vec<PrFile>,
    /// More than GitHub lists (it lists at most 3000): `files` is the first of them.
    pub truncated: bool,
}

/// An open repository that has a pull request's repository as a remote (`inbox_repo_match`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InboxRepoMatch {
    pub repo_id: u32,
    /// The remote that names the pull request's head repository, if one does: its branch
    /// can be checked out from there.
    pub head_remote: Option<String>,
}

/// What a write from the Pull requests page did (`inbox_pr_write`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InboxWritten {
    /// It was sent.
    pub done: bool,
    /// What happened, as one plain sentence.
    pub message: String,
    /// `gh`'s own output, on failure.
    pub detail: Option<String>,
}

/// What `pr_details` gives of one pull request, as `gh` knows it now: where it stands for
/// merging, its checks, and its comments (read-only).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrDetails {
    pub number: u32,
    /// Its page (an `https://` address), as `gh` gave it.
    pub url: String,
    /// Its description as written: untrusted Markdown, drawn as the comments are.
    pub body: String,
    /// Who opened it (a bot's `[bot]` taken off), when `gh` says.
    pub author: Option<String>,
    pub author_is_bot: bool,
    /// When it was opened, unix milliseconds.
    pub created_at_ms: Option<i64>,
    /// Open, merged or closed as `gh` says it now (the list shown may be older).
    pub state: PrLifecycle,
    pub merge: MergeStatus,
    pub review: ReviewDecision,
    /// Its checks, in the order `gh` gave them (the UI orders them).
    pub checks: Vec<PrCheck>,
    pub checks_summary: ChecksSummary,
    /// Conversation comments, review summaries and review threads, oldest first: the newest
    /// [`crate::pr_details::MAX_COMMENTS`] of them.
    pub comments: Vec<PrComment>,
    /// Older comments left out (more than were kept).
    pub comments_omitted: u32,
    /// Why the review threads (code comments) could not be read, when they could not: the
    /// rest is still shown.
    pub threads_error: Option<String>,
    /// More review threads than were read (the first 50 are).
    pub threads_partial: bool,
    /// The user can add a comment to the conversation (`pr_comment`), as far as GitHub's answer
    /// tells: not when the repository is archived, nor when the conversation is locked and the
    /// user cannot write to the repository. True when the review threads' query failed (a
    /// comment that cannot be made then fails, and says why).
    pub can_comment: bool,
    /// When this was read from `gh`, unix milliseconds.
    pub loaded_at_ms: i64,
}

/// A pull request's state as `gh pr view` says it now. Serialized lowercase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PrLifecycle {
    Open,
    Merged,
    Closed,
    Unknown,
}

/// Where a pull request stands for merging (GitHub's `mergeStateStatus`, with its draft and
/// conflict flags). Serialized snake_case.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MergeStatus {
    /// A draft: not ready for review.
    Draft,
    /// Its head conflicts with the base.
    Conflicts,
    /// Its head is behind the base, which a rule requires it to be up to date with.
    Behind,
    /// A rule blocks the merge (a required review or check).
    Blocked,
    /// Mergeable, but some check is failing or still running.
    Unstable,
    /// Ready to merge.
    Ready,
    /// GitHub has not worked it out (yet), or said something else.
    Unknown,
}

/// The review decision GitHub gives a pull request. Serialized snake_case.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewDecision {
    /// None given (no review rule, or no decision yet).
    None,
    Approved,
    ChangesRequested,
    ReviewRequired,
}

/// One check of a pull request: a check run (GitHub Actions and apps) or a commit status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrCheck {
    pub name: String,
    /// The workflow it is a job of (check runs of GitHub Actions), if any.
    pub workflow: Option<String>,
    pub state: CheckState,
    pub started_at_ms: Option<i64>,
    pub completed_at_ms: Option<i64>,
    /// Its page (an `https://` address), if it has one.
    pub url: Option<String>,
}

/// How a check stands. Serialized lowercase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CheckState {
    /// Queued or running.
    Pending,
    Passing,
    Failing,
    Skipped,
    Cancelled,
    Neutral,
    /// Said in a way this version does not know.
    Unknown,
}

/// How many checks stand each way.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChecksSummary {
    pub total: u32,
    pub passing: u32,
    pub failing: u32,
    pub pending: u32,
    pub skipped: u32,
    pub cancelled: u32,
    pub neutral: u32,
    pub unknown: u32,
}

/// What a comment of a pull request is. Serialized lowercase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CommentKind {
    /// A comment on the conversation.
    Comment,
    /// A review's summary (its body; reviews with none are left out).
    Review,
    /// A review thread on the code: its first comment, with the replies under it.
    Thread,
}

/// A review's verdict, for its summary. Serialized snake_case.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewState {
    Approved,
    ChangesRequested,
    Commented,
    Dismissed,
    Pending,
    Unknown,
}

/// One comment of a pull request (see [`CommentKind`]). Its body is untrusted Markdown, as
/// written (the UI renders it without its HTML).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrComment {
    /// GitHub's id of it.
    pub id: String,
    pub kind: CommentKind,
    /// Its author's login (without a bot's `[bot]`); `ghost` for a deleted account.
    pub author: String,
    pub is_bot: bool,
    pub created_at_ms: Option<i64>,
    pub body: String,
    /// Its page on GitHub (an `https://` address).
    pub url: String,
    /// A review summary's verdict.
    pub review_state: Option<ReviewState>,
    /// A review thread's place in the code, state and replies.
    pub thread: Option<PrThread>,
    /// Hidden on GitHub (minimized) by a maintainer.
    pub minimized: bool,
}

/// Where a review thread is, how it stands, and its replies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrThread {
    /// GitHub's node id of the thread (`PRRT_…`), which `pr_reply` and `pr_resolve` name;
    /// empty when GitHub did not give it (nothing can then be done to the thread here).
    pub id: String,
    pub path: String,
    /// Its line in the file (its original line once outdated), if it is on one.
    pub line: Option<u32>,
    pub resolved: bool,
    /// The code it is on has changed since.
    pub outdated: bool,
    /// The comments after the first, oldest first.
    pub replies: Vec<PrReply>,
    /// What the user may do to it, as GitHub says (`viewerCanReply`, `viewerCanResolve`,
    /// `viewerCanUnresolve`); false when it did not say.
    pub can_reply: bool,
    pub can_resolve: bool,
    pub can_unresolve: bool,
}

/// A reply in a review thread.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrReply {
    pub id: String,
    pub author: String,
    pub is_bot: bool,
    pub created_at_ms: Option<i64>,
    pub body: String,
    pub url: String,
}

/// Change counts for one worktree.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorktreeStatus {
    /// Tracked paths with staged or unstaged changes, conflicts included.
    pub changed: u32,
    pub untracked: u32,
    pub conflicted: u32,
    /// The conflicted paths, relative to the worktree, sorted: the first
    /// [`MAX_CONFLICTED_PATHS`] of them.
    pub conflicted_paths: Vec<String>,
}

/// Most conflicted paths a [`WorktreeStatus`] names.
pub const MAX_CONFLICTED_PATHS: usize = 200;

/// How a file in a worktree differs from HEAD, as the commit panel lists it. Serialized as
/// its single letter (`"?"` for untracked).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EntryStatus {
    /// Modified.
    M,
    /// Added (staged as new, or added with intent to add).
    A,
    /// Deleted (staged, or gone from the working tree).
    D,
    /// Renamed (`orig_path` is set).
    R,
    /// Copied (`orig_path` is set).
    C,
    /// Type changed (a file became a symlink, say).
    T,
    /// Unmerged: it has conflicts.
    U,
    /// Untracked.
    #[serde(rename = "?")]
    Untracked,
}

/// One changed file of a worktree (`worktree_files`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileEntry {
    /// Relative to the worktree.
    pub path: String,
    /// The other side of a rename or copy: the path it came from.
    pub orig_path: Option<String>,
    pub status: EntryStatus,
    /// The index differs from HEAD for it.
    pub staged: bool,
    /// The working tree differs from the index for it (always for untracked and unmerged
    /// files).
    pub unstaged: bool,
    /// It can be ticked: false when its name (or a rename's other name) is not valid UTF-8,
    /// which the app cannot hand back to git exactly.
    pub committable: bool,
    /// Why it cannot be ticked, when `committable` is false.
    pub reason: Option<String>,
}

/// What `worktree_files` returns: the worktree's changed files sorted by path, the first
/// [`MAX_LISTED_FILES`] of them; `truncated` when there are more.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorktreeFiles {
    pub files: Vec<FileEntry>,
    pub truncated: bool,
    /// While a merge is stopped there: the message git prepared for it (`MERGE_MSG`, its
    /// `#` comment lines removed, trimmed), which the panel offers; else `None`.
    pub merge_message: Option<String>,
    /// The remote Commit & Push sends the branch checked out there to (its namesake there),
    /// by git's own rule, as `pr_create` pushes it too; `None` when detached or not clear.
    pub push_remote: Option<String>,
}

/// Most files `worktree_files` lists.
pub const MAX_LISTED_FILES: usize = 5000;

/// What `branch_files` returns: the files a worktree's branch changes in its own commits,
/// compared from where it left its base (`merge-base(base, HEAD)..HEAD`, renames found), in
/// git's order (by path), the first [`MAX_BRANCH_FILES`] of them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchFiles {
    /// The branch checked out there.
    pub branch: String,
    /// What it is compared with: a remote-tracking branch (`origin/main`), or a local branch
    /// when a pull request's base is only that.
    pub base: String,
    /// The commit `base` points at, as the snapshot had it.
    pub base_commit: String,
    /// Where the branch left the base (`git merge-base`).
    pub merge_base: String,
    /// The branch's commit (HEAD there).
    pub head: String,
    pub files: Vec<FileChange>,
    /// How many files it changes in all (more than `files` holds when cut).
    pub total: u32,
}

/// Most files `branch_files` lists.
pub const MAX_BRANCH_FILES: usize = 500;

/// How a file changed in a commit. Serialized as its single letter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FileStatus {
    /// Added.
    A,
    /// Modified.
    M,
    /// Deleted.
    D,
    /// Renamed (`old_path` is set).
    R,
    /// Copied (`old_path` is set).
    C,
    /// Type changed (for example a file became a symlink).
    T,
}

/// One file changed by a commit, compared with its first parent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileChange {
    pub path: String,
    /// Source path of a rename or copy.
    pub old_path: Option<String>,
    pub status: FileStatus,
    /// Lines added; `None` for binary files.
    pub additions: Option<u32>,
    /// Lines deleted; `None` for binary files.
    pub deletions: Option<u32>,
}

/// Everything the details pane shows for one commit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitDetails {
    pub hash: String,
    pub parents: Vec<String>,
    pub author: String,
    pub author_email: String,
    /// Unix seconds.
    pub author_time: i64,
    pub committer: String,
    pub committer_email: String,
    /// Unix seconds.
    pub commit_time: i64,
    /// Full message (subject and body), trailing whitespace removed.
    pub message: String,
    pub files: Vec<FileChange>,
    /// The commit's parents are missing because the repository is a shallow clone and this
    /// is where its history was cut (`parents` is then empty, though it is no root commit).
    pub shallow_boundary: bool,
}

/// Where a file is looked at for its history and blame (`file_history`, `file_blame`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum FileAt {
    /// In worktree `worktree` (one of the repository's): its history from that worktree's
    /// HEAD, its blame of the file as it is on the disk.
    #[serde(rename_all = "camelCase")]
    Worktree { worktree: std::path::PathBuf },
    /// In commit `commit` (a full object name): its history from there, its blame as the
    /// commit has it.
    #[serde(rename_all = "camelCase")]
    Commit { commit: String },
}

/// One commit that changed a file (`file_history`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileCommit {
    pub hash: String,
    pub parents: Vec<String>,
    pub author: String,
    /// Author time, unix seconds.
    pub time: i64,
    pub subject: String,
    /// The file's name in this commit (it may have had another: history follows renames).
    pub path: String,
    /// Its name before, when this commit renamed or copied it.
    pub old_path: Option<String>,
    pub status: EntryStatus,
}

/// What `file_history` gives: the commits that changed the file, newest first. `truncated`:
/// there are more than are listed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileHistory {
    pub commits: Vec<FileCommit>,
    pub truncated: bool,
}

/// A commit a blame's lines are from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlameCommit {
    /// All zeros for lines not committed yet.
    pub hash: String,
    pub uncommitted: bool,
    pub author: String,
    /// Author time, unix seconds.
    pub time: i64,
    pub subject: String,
}

/// What a blame holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum BlameBody {
    /// The file's lines (without their line ends) and, for each, the index in `commits` of
    /// the commit it is from.
    Lines {
        commits: Vec<BlameCommit>,
        lines: Vec<String>,
        owners: Vec<u32>,
    },
    Binary,
    /// Past what gg reads for a blame.
    TooLarge,
    /// The file is not there (not in that commit, or never committed).
    Missing,
    /// A worktree's file that is deleted on the disk (it may still be committed).
    Deleted,
}

/// One file's blame (`file_blame`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileBlame {
    pub path: String,
    pub body: BlameBody,
}

/// What `file_diff` compares one file in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum DiffSource {
    /// The working tree of worktree `worktree` (one of the repository's) against its HEAD
    /// (the empty tree before its first commit): the Commit tab's file. `untracked`: the
    /// file is new and untracked (read from the disk, every line added).
    #[serde(rename_all = "camelCase")]
    Worktree {
        worktree: std::path::PathBuf,
        #[serde(default)]
        untracked: bool,
    },
    /// Commit `to` against commit `from`, or against the empty tree when `from` is `None`:
    /// a commit against its first parent (a root commit against nothing), Committed on
    /// branch from where the branch left its base. Both full object names.
    #[serde(rename_all = "camelCase")]
    Commits { from: Option<String>, to: String },
}

/// How a line of a diff reads. Serialized lowercase (`"add"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiffLineKind {
    /// Unchanged, shown for context.
    Context,
    /// Added.
    Add,
    /// Removed.
    Del,
    /// git's own note on the line before it ("No newline at end of file"), as git says it.
    Note,
}

/// One line of a hunk: its kind, its number on the old side and on the new side (none on the
/// side it is not on, nor for a note), and its text without the `+`/`-`/space git puts before
/// it and without its line ending. `cr`: it ended in CR LF (the CR is not in `text`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffLine {
    pub kind: DiffLineKind,
    pub old: Option<u32>,
    pub new: Option<u32>,
    pub text: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cr: bool,
}

/// One hunk of a diff: where it starts and how many lines it spans on each side (git's
/// `@@ -a,b +c,d @@`), the function git names after that header (empty when none), and its
/// lines.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffHunk {
    pub old_start: u32,
    pub old_lines: u32,
    pub new_start: u32,
    pub new_lines: u32,
    pub header: String,
    pub lines: Vec<DiffLine>,
}

/// What a file's diff holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum DiffBody {
    /// Lines that changed, in hunks. `truncated`: shown anyway past the hard limit, only the
    /// first hunks are here.
    Text {
        hunks: Vec<DiffHunk>,
        truncated: bool,
    },
    /// A binary file: no lines are shown.
    Binary,
    /// More than gg reads by itself: `size` is the file's size in bytes when known;
    /// `can_show` whether "Show anyway" may read it (it is under the hard limit, or the first
    /// part of it is shown).
    #[serde(rename_all = "camelCase")]
    TooLarge { size: Option<u64>, can_show: bool },
    /// No line changed: the header says what did (a rename, a mode, an empty file).
    NoText,
    /// A submodule moved from commit `old` to `new` (`None` where it was added or removed).
    Submodule {
        old: Option<String>,
        new: Option<String>,
    },
    /// git sees no difference now (committed, or put back as it was).
    Unchanged,
    /// The file is not there any more (an untracked file deleted).
    Missing,
    /// GitHub gave no lines for it (a large or binary file: it leaves them out).
    NotGiven,
}

/// One file's diff (`file_diff`, `patch_diff`): its path (and the one before a rename or a
/// copy), how it changed (`M`, `A`, `D`, `R`, `C`, `T`, `?` for untracked), its modes before
/// and after when git says them (`100644`, `100755`, `120000`, `160000`), how alike a
/// rename's sides are (percent), the lines added and removed, whether it has conflicts (the
/// working tree's copy, with git's markers), and its body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileDiff {
    pub path: String,
    pub old_path: Option<String>,
    pub status: EntryStatus,
    pub old_mode: Option<String>,
    pub new_mode: Option<String>,
    pub similarity: Option<u32>,
    pub additions: u32,
    pub deletions: u32,
    pub conflicted: bool,
    pub body: DiffBody,
    /// The ticket its syntax colours wait under (`diff_syntax`), when they are being worked
    /// out: none when the setting is off, or the diff has no lines to colour.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub syntax: Option<u64>,
}

/// Kind of a ref. Serialized lowercase (`"branch"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RefKind {
    /// Local branch (`refs/heads/`).
    Branch,
    /// Remote-tracking branch (`refs/remotes/`).
    Remote,
    /// Tag (`refs/tags/`).
    Tag,
    /// Stash entry (`stash@{0}`); only ever a label, never read as a ref.
    Stash,
}

/// What HEAD points at in a worktree.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HeadInfo {
    /// Short name of the checked-out branch; `None` when detached.
    pub branch: Option<String>,
    /// The checked-out commit; `None` before the branch's first commit.
    pub hash: Option<String>,
}

/// Progress of `git fetch` for one repository.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FetchState {
    pub running: bool,
    /// Why the last fetch failed, in one line: git's first `fatal:` or `error:` line (with
    /// several remotes, the lines of those that fetched come first), else its last line;
    /// `None` after a success.
    pub last_error: Option<String>,
    /// git's stderr of the last failed (or timed-out) fetch, its last 8 KiB at most; `None`
    /// after a success or when git said nothing.
    pub last_error_detail: Option<String>,
    /// When the last fetch finished, unix milliseconds.
    pub last_at_ms: Option<i64>,
    /// When the repository was last fetched, by gg or by anything else (a terminal, an
    /// editor, a pull), unix milliseconds: the newest `FETCH_HEAD` among its worktrees that
    /// holds something (git writes one on every fetch; one that could not reach its remote
    /// leaves it empty), and never earlier than what was known before. `None` while nothing
    /// says (a fresh clone, or the last fetch before gg opened it failed). Read without git,
    /// on every refresh.
    pub fetched_at_ms: Option<i64>,
}

/// Everything the UI shows about an open repository, apart from its rows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoSnapshot {
    pub repo_id: u32,
    /// File name of `root_path`.
    pub name: String,
    /// The main worktree.
    pub root_path: String,
    /// The worktree the repository was opened from; HEAD, status and the uncommitted row
    /// refer to it.
    pub active_worktree: String,
    /// Changes whenever rows may have changed; `rows()` with another generation fails.
    pub generation: u64,
    pub total_rows: u32,
    /// The log is still being read.
    pub loading: bool,
    /// Highest lane index used by the rows laid out so far.
    pub max_lane: u16,
    pub head: HeadInfo,
    /// Local branch short names, sorted.
    pub branches: Vec<String>,
    /// Remote-tracking branch short names (`origin/main`), sorted.
    pub remote_branches: Vec<String>,
    /// The commit each of `branches` points at: `branch_tips[i]` is that of `branches[i]`.
    pub branch_tips: Vec<BranchTip>,
    /// The commit each of `remote_branches` points at, in the same order.
    pub remote_branch_tips: Vec<BranchTip>,
    pub remotes: Vec<String>,
    pub worktrees: Vec<WorktreeInfo>,
    /// Status of the active worktree.
    pub status: WorktreeStatus,
    /// The uncommitted row's subject for `status` ("Uncommitted changes (3)"): a count that
    /// changes moves no row, so rows already read may carry an older one.
    pub uncommitted_subject: String,
    pub view_options: ViewOptions,
    pub fetch: FetchState,
    /// The operation running on this repository, if any.
    pub op: Option<RunningOp>,
    /// The open pull requests: whether they are known (see [`PrState`]).
    pub prs: PrState,
    /// The open pull request of each local branch that has one (by its short name), from the
    /// list last loaded: whatever the graph shows of the branch.
    pub branch_prs: BTreeMap<String, PullRequest>,
    /// Each remote's default branch, as its `HEAD` names it (`origin` → `main`; a clone sets
    /// it, as `git remote set-head` does): none for a remote without one.
    pub remote_heads: BTreeMap<String, String>,
    /// A merge, rebase, cherry-pick or revert git stopped in, if any.
    pub in_progress: Option<InProgress>,
    /// Grows by one, per repository, with each snapshot that changes anything (every
    /// `repo-changed`) and with every operation's outcome; a plain read repeats the latest.
    /// The UI drops a snapshot whose `seq` is below the one it has.
    pub seq: u64,
}

/// The commit a branch points at, as the branch picker shows it: read with the branches
/// themselves (one `for-each-ref`), never per branch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchTip {
    /// Full hash.
    pub hash: String,
    /// Committer time, unix seconds (0 when unknown).
    pub time: i64,
    pub author: String,
    pub subject: String,
}

/// The operation a repository is busy with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunningOp {
    pub id: u64,
    pub title: String,
    /// When it started running (not when it was asked for), unix milliseconds.
    pub started_at_ms: i64,
    /// Requests waiting behind it.
    pub queued: u32,
}

/// The uncommitted row's subject for a worktree whose status is `status`: its changed and
/// untracked files counted.
pub fn uncommitted_subject(status: &WorktreeStatus) -> String {
    format!(
        "Uncommitted changes ({})",
        status.changed.saturating_add(status.untracked)
    )
}

/// What git is in the middle of. Serialized as `"merge"`, `"rebase"`, `"cherry-pick"`,
/// `"revert"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum InProgressKind {
    Merge,
    Rebase,
    CherryPick,
    Revert,
}

/// A merge, rebase, cherry-pick or revert that git stopped in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InProgress {
    pub kind: InProgressKind,
    /// The conflicted (unmerged) files, relative to the worktree, sorted by path: the first
    /// [`MAX_CONFLICTED_PATHS`] of them, each with how far it is resolved.
    pub files: Vec<ConflictFile>,
    /// How many files are conflicted in all (`files` names at most 200).
    pub file_count: u32,
    /// Rebase only: the step git stopped at, and how many there are.
    pub step: Option<u32>,
    pub total: Option<u32>,
    /// What is being applied: the incoming branch or the commit's subject.
    pub subject: Option<String>,
    /// What comes in: for a merge, the branch or ref being merged (as the app asked
    /// for it when it started the merge, else the first local branch, remote branch or tag
    /// at that commit, else its 8-character hash); for a rebase, what it goes onto (found the
    /// same way); for a cherry-pick or revert, the 8-character hash of the commit applied.
    pub incoming: Option<String>,
    /// Rebase only: the branch being rebased (git's `head-name`), if it is one.
    pub rebasing: Option<String>,
    /// Rebase, cherry-pick or revert: the commit git stopped on, in full (`REBASE_HEAD`,
    /// `CHERRY_PICK_HEAD`, `REVERT_HEAD`), which a skip leaves out; `None` for a merge,
    /// or when git keeps none.
    pub commit: Option<String>,
    /// The commit stopped on has no changes left: nothing is conflicted, and the index and
    /// the tracked files are as HEAD has them (read-only). Continuing would make an empty
    /// commit, which git refuses: the way on is to skip it, or abort.
    pub empty: bool,
}

impl InProgress {
    /// The paths of `files`.
    pub fn paths(&self) -> Vec<&str> {
        self.files.iter().map(|f| f.path.as_str()).collect()
    }
}

/// A conflicted file and how far it is resolved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictFile {
    pub path: String,
    pub state: ConflictState,
}

/// How far a conflicted file is resolved, as the core can judge from the working tree.
/// Serialized lowercase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConflictState {
    /// A text file that still has a conflict-marker line (`<<<<<<<` or `>>>>>>>`, of the
    /// file's `conflict-marker-size`).
    Markers,
    /// git kept one side and left no markers (a binary file, a file deleted or added on one
    /// side, a `merge` attribute that does not merge text), or the file cannot be judged
    /// (unreadable, over 8 MiB): only the user can say.
    Undecided,
    /// A text file with no conflict-marker line left.
    Resolved,
}

/// A ref shown on a row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RefLabel {
    pub kind: RefKind,
    /// Short name: `main`, `origin/main`, `v1.0`.
    pub name: String,
    /// Branch only: remotes whose same-named branch is at this commit.
    pub remotes: Vec<String>,
    /// Checked out in the active worktree.
    pub current: bool,
    /// Path of a worktree that has this branch checked out.
    pub worktree_path: Option<String>,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    /// Branch and remote branch only: its open pull request, if one is known (in full: its
    /// marker shows its title and opens its page).
    pub pr: Option<PullRequest>,
}

/// Whether a row is a commit or the synthetic row for uncommitted changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RowKind {
    Commit,
    Uncommitted,
    /// A stash entry.
    Stash,
}

/// One row of the graph.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitRow {
    pub index: u32,
    pub kind: RowKind,
    /// Full hash; `"UNCOMMITTED"` for the uncommitted row.
    pub hash: String,
    pub parents: Vec<String>,
    pub author: String,
    pub email: String,
    /// Author time, unix seconds.
    pub time: i64,
    pub subject: String,
    pub lane: u16,
    pub color: u16,
    pub edges: Vec<Edge>,
    pub labels: Vec<RefLabel>,
    /// The commit the active worktree's HEAD points at.
    pub is_head: bool,
    pub is_merge: bool,
    /// Paths of worktrees whose detached HEAD is at this commit.
    pub detached_worktrees: Vec<String>,
}

/// Rows of one generation whose commit message matches a search (see `search_bodies`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BodyHits {
    pub generation: u64,
    /// Ascending row indices.
    pub rows: Vec<u32>,
}

/// A window of rows of one generation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RowsPage {
    pub generation: u64,
    pub start: u32,
    pub rows: Vec<CommitRow>,
}

/// Color theme. Serialized lowercase (`"system"`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    /// Follow the operating system.
    #[default]
    System,
    Light,
    Dark,
}

/// How dates are shown (the graph, the details, the command log, tooltips). Serialized
/// lowercase (`"standard"`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DateFormat {
    /// Day, month and year, then the time: "12 Nov 2026 16:02" (what the app always showed).
    #[default]
    Standard,
    /// How long ago: "3 days ago" (the date itself in tooltips).
    Relative,
    /// ISO 8601: "2026-11-12 16:02".
    Iso,
    /// The operating system's own format for the user's language and region.
    Locale,
}

/// User settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub theme: Theme,
    /// Seconds between background fetches; 0 turns them off, otherwise 30..=86400.
    pub fetch_interval_secs: u32,
    /// Program (and arguments) that opens files (`{path}` in it stands for the file or folder,
    /// else it is added last); `None` uses the system's default opener.
    pub editor_command: Option<String>,
    /// Program (and arguments) that opens a terminal in a folder (`{path}` in it stands for the
    /// folder, else the folder is added last); `None` uses the platform's terminal.
    pub terminal_command: Option<String>,
    /// Where new worktrees go by default, relative to the main worktree: `{repo}` is the
    /// main worktree's folder name, `{branch}` the branch made safe for a folder name.
    pub worktree_pattern: String,
    /// How dates are shown.
    pub date_format: DateFormat,
    /// Whether gg looks for a new version of itself shortly after it starts and about once a
    /// day while it runs (see [`crate::update`]).
    pub check_for_updates: bool,
    /// Whether each update check also sends one small request to gg.shakirul.com, which
    /// counts it anonymously (version, system, processor, country and the first-of-the-day
    /// and first-of-the-month flags); updates come from GitHub either way. Off, no such
    /// request is made (see [`crate::update::Count`]).
    pub count_usage: bool,
    /// Whether a push the user asks for shows the side panel's Pull request tab for the
    /// branch pushed, when the branch has no open pull request (and is not the default
    /// branch, and pull requests can be made there). The UI decides; the core keeps it.
    pub open_pr_tab_after_push: bool,
    /// Which command-line AI tool "Generate with AI" runs (see [`crate::ai`]).
    pub ai_tool: AiToolChoice,
    /// The model each tool is run with, by tool (`claude`, `codex`): an empty value runs the
    /// tool's own default; a tool not listed takes gg's default for it (`haiku` for Claude
    /// Code, the tool's own default for Codex).
    pub ai_models: BTreeMap<String, String>,
    /// The prompt template for a commit message; `None` is gg's default.
    pub ai_commit_prompt: Option<String>,
    /// The prompt template for a pull request's title and description; `None` is gg's default.
    pub ai_pr_prompt: Option<String>,
    /// The tools whose first-use notice (what is sent, and to whom) the user went on from.
    pub ai_notice_seen: Vec<AiTool>,
    /// The folder the Clone dialog clones into by default (a full path); `None` is the
    /// platform's (`AppState::clone_dir_default`). Made only when a clone goes there.
    pub clone_dir: Option<String>,
    /// Whether the diff view wraps long lines (off: they scroll sideways).
    pub diff_wrap: bool,
    /// Whether the diff view colours code by its syntax (off: no colouring work at all).
    pub diff_syntax: bool,
}

/// A command-line AI tool gg can run for "Generate with AI" (see [`crate::ai`]). Serialized
/// lowercase (`"claude"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AiTool {
    /// Claude Code (`claude`).
    Claude,
    /// Codex (`codex`).
    Codex,
}

impl AiTool {
    /// Its id, as settings and the UI name it.
    pub fn id(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
        }
    }
}

/// Which tool "Generate with AI" runs: the first installed in gg's order (Claude Code, then
/// Codex), or the one named.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AiToolChoice {
    #[default]
    Auto,
    Claude,
    Codex,
}

/// One AI tool as gg finds it on this computer (`ai_tools`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiToolInfo {
    pub tool: AiTool,
    /// "Claude Code".
    pub name: String,
    /// Who it sends prompts to: "Anthropic".
    pub provider: String,
    pub installed: bool,
    /// Its version, when it was asked (`versions`) and answered.
    pub version: Option<String>,
    /// Where it was found.
    pub path: Option<String>,
    /// Its official install page.
    pub install_url: String,
    /// What to run in a terminal to sign in ("claude", "codex login").
    pub sign_in: String,
    /// gg's default model for it ("" for the tool's own).
    pub default_model: String,
    /// A short list of models to offer; any other can be typed.
    pub models: Vec<String>,
}

/// What `ai_tools` returns: each tool, and the one "Generate with AI" runs with the settings
/// as they are (none when it is not installed).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiTools {
    pub tools: Vec<AiToolInfo>,
    pub chosen: Option<AiTool>,
    /// gg's default prompt templates, and the variables each takes, for the settings.
    pub commit_prompt: String,
    pub commit_variables: Vec<String>,
    pub pr_prompt: String,
    pub pr_variables: Vec<String>,
}

/// What "Generate with AI" is asked to write (`ai_generate`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum AiTask {
    /// A commit message for the files `paths` (as the commit panel lists them) of the
    /// worktree at `path`: what a commit of them would record.
    Commit { path: String, paths: Vec<String> },
    /// A pull request's title and description for local branch `branch` going into `base`
    /// on `base_remote` (its local namesake when the remote does not have it), with what the
    /// form holds now.
    Pr {
        branch: String,
        base: String,
        base_remote: Option<String>,
        title: String,
        body: String,
        draft: bool,
    },
}

/// Why "Generate with AI" gave no text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AiFailureKind {
    /// The tool chosen is not installed (or none is).
    NoTool,
    /// The tool is not signed in.
    SignedOut,
    /// The tool says a usage or rate limit is reached.
    Limited,
    /// It did not answer in time.
    TimedOut,
    /// The user cancelled it.
    Cancelled,
    /// It answered nothing usable.
    Empty,
    /// There is nothing to describe (no change ticked, no commit ahead of the base).
    Nothing,
    /// The tool does not know the model set.
    BadModel,
    /// Anything else: its own message.
    Failed,
}

/// What `ai_generate` returns.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "status",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum AiOutcome {
    /// The text written: a commit message (`message`), or a pull request's `title`, `body` and
    /// `draft`.
    Done {
        tool: AiTool,
        /// The model it ran with ("" for the tool's own default).
        model: String,
        message: Option<String>,
        title: Option<String>,
        body: Option<String>,
        draft: Option<bool>,
        /// The first command log record of this generation.
        log_from: u64,
    },
    Failed {
        tool: Option<AiTool>,
        kind: AiFailureKind,
        message: String,
        /// The tool's own output, when it said something.
        detail: String,
        log_from: u64,
    },
}

/// The default [`Settings::worktree_pattern`].
pub const DEFAULT_WORKTREE_PATTERN: &str = "../{repo}.worktrees/{branch}";

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: Theme::System,
            fetch_interval_secs: 300,
            editor_command: None,
            terminal_command: None,
            worktree_pattern: DEFAULT_WORKTREE_PATTERN.to_owned(),
            date_format: DateFormat::Standard,
            check_for_updates: true,
            count_usage: true,
            open_pr_tab_after_push: true,
            ai_tool: AiToolChoice::Auto,
            ai_models: BTreeMap::new(),
            ai_commit_prompt: None,
            ai_pr_prompt: None,
            ai_notice_seen: Vec::new(),
            clone_dir: None,
            diff_wrap: false,
            diff_syntax: true,
        }
    }
}

/// Preferences kept per repository (by its main worktree's path).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoPrefs {
    /// Merges create a merge commit even when a fast-forward is possible.
    pub merge_no_ff: bool,
    /// The worktree the repository acts in (symlinks resolved); `None` is the main one. Set
    /// by the core when the active worktree changes; one that is gone counts as the main.
    pub active_worktree: Option<String>,
    /// The side panel (worktrees) is shown while the window is wide enough to dock it.
    pub side_panel: bool,
    /// The base each branch's last pull request was made into (branch → base), offered for
    /// that branch's next one. (An older `prBase`, one base for every branch, is ignored.)
    pub pr_bases: BTreeMap<String, String>,
}

/// Most branches whose pull request base [`RepoPrefs::pr_bases`] keeps per repository.
pub const MAX_PR_BASES: usize = 200;

impl Default for RepoPrefs {
    fn default() -> Self {
        Self {
            merge_no_ff: true,
            active_worktree: None,
            side_panel: true,
            pr_bases: BTreeMap::new(),
        }
    }
}

/// What a merge takes in. Serialized lowercase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MergeTargetKind {
    Branch,
    Remote,
    Commit,
}

/// A merge's source: a branch name, a remote branch (`origin/x`) or a full commit hash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MergeTarget {
    pub kind: MergeTargetKind,
    pub name: String,
}

/// `git reset` mode. Serialized lowercase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ResetMode {
    Soft,
    Mixed,
    Hard,
}

/// How a pull integrates: as the user's git config says, by merging or by rebasing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PullMode {
    Default,
    Merge,
    Rebase,
}

/// One operation the user asked for. Serialized with its name in `op`
/// (`{"op": "create_branch", "name": ..}`); field names camelCase.
///
/// A request on the branch checked out (reset, merge, rebase, cherry-pick, revert, pull of
/// it, stash apply and pop, commit, continue, abort, skip) carries `expect_head`: HEAD as the UI showed it when
/// the user asked. The core refuses it, running nothing, when HEAD is on another branch
/// (or detached, or another commit while detached) by its turn; reset, commit, continue,
/// abort and skip also when the commit moved.
///
/// Every request that runs in a working directory (all but push, push_tag, delete_tag,
/// delete_remote_branch, fetch_into_local, the worktree operations and the pull request ones) carries `expect_worktree`: the active worktree
/// the UI showed. The core refuses it, running nothing, when another worktree is active by
/// its turn, so switching worktrees never redirects a request already asked for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "op",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum OpRequest {
    CheckoutBranch {
        branch: String,
        fast_forward: bool,
        /// The active worktree the UI showed (`activeWorktree`): it runs only there.
        expect_worktree: String,
    },
    CheckoutRemote {
        remote_branch: String,
        local_name: String,
        /// The active worktree the UI showed (`activeWorktree`): it runs only there.
        expect_worktree: String,
    },
    CheckoutCommit {
        hash: String,
        /// The active worktree the UI showed (`activeWorktree`): it runs only there.
        expect_worktree: String,
    },
    CreateBranch {
        name: String,
        /// The commit the branch starts at (a full hash, like every commit field here).
        at: String,
        checkout: bool,
        /// The active worktree the UI showed (`activeWorktree`): it runs only there.
        expect_worktree: String,
    },
    RenameBranch {
        branch: String,
        new_name: String,
        /// The active worktree the UI showed (`activeWorktree`): it runs only there.
        expect_worktree: String,
    },
    DeleteBranch {
        branch: String,
        /// The active worktree the UI showed (`activeWorktree`): it runs only there.
        expect_worktree: String,
    },
    Merge {
        target: MergeTarget,
        no_ff: bool,
        squash: bool,
        no_commit: bool,
        expect_head: HeadInfo,
        /// The active worktree the UI showed (`activeWorktree`): it runs only there.
        expect_worktree: String,
    },
    Rebase {
        /// A local or remote branch name.
        onto: String,
        expect_head: HeadInfo,
        /// The active worktree the UI showed (`activeWorktree`): it runs only there.
        expect_worktree: String,
    },
    CherryPick {
        hash: String,
        mainline: Option<u32>,
        no_commit: bool,
        expect_head: HeadInfo,
        /// The active worktree the UI showed (`activeWorktree`): it runs only there.
        expect_worktree: String,
    },
    Revert {
        hash: String,
        mainline: Option<u32>,
        expect_head: HeadInfo,
        /// The active worktree the UI showed (`activeWorktree`): it runs only there.
        expect_worktree: String,
    },
    Reset {
        hash: String,
        mode: ResetMode,
        expect_head: HeadInfo,
        /// The active worktree the UI showed (`activeWorktree`): it runs only there.
        expect_worktree: String,
    },
    CreateTag {
        name: String,
        hash: String,
        /// Set: an annotated tag with this message.
        message: Option<String>,
        /// The active worktree the UI showed (`activeWorktree`): it runs only there.
        expect_worktree: String,
    },
    DeleteTag {
        name: String,
        /// Set: also delete it on this remote.
        remote: Option<String>,
    },
    PushTag {
        name: String,
        remote: String,
    },
    /// Pushes `branch` to the branch of the same name on `remote`, or to `to`, a
    /// branch of another name there, which must be the branch's upstream (the user picked it
    /// in the Push dialog). A branch without an upstream gets this one; an existing upstream
    /// is never changed.
    Push {
        branch: String,
        remote: String,
        to: Option<String>,
        /// With lease: the `force_push` danger's token, once confirmed, is the commit the
        /// remote branch must still be at (`--force-with-lease=<ref>:<token>`).
        force: bool,
    },
    Pull {
        branch: String,
        mode: PullMode,
        /// Checked when the branch pulled is the one checked out, then or now.
        expect_head: HeadInfo,
        /// The active worktree the UI showed (`activeWorktree`): it runs only there.
        expect_worktree: String,
    },
    FetchIntoLocal {
        remote_branch: String,
        local_name: String,
    },
    DeleteRemoteBranch {
        remote: String,
        branch: String,
    },
    /// Stashes the uncommitted changes; with `paths` (relative to the worktree, as
    /// `worktree_files` lists them; either side of a rename stands for both), only those
    /// files' changes, an untracked one among them too.
    StashSave {
        message: Option<String>,
        include_untracked: bool,
        paths: Vec<String>,
        /// The active worktree the UI showed (`activeWorktree`): it runs only there.
        expect_worktree: String,
    },
    /// `stash` is the stash's commit hash. Its changes go into the branch checked out: the
    /// one the UI showed (`expect_head`, its branch only).
    StashApply {
        stash: String,
        expect_head: HeadInfo,
        /// The active worktree the UI showed (`activeWorktree`): it runs only there.
        expect_worktree: String,
    },
    StashPop {
        stash: String,
        expect_head: HeadInfo,
        /// The active worktree the UI showed (`activeWorktree`): it runs only there.
        expect_worktree: String,
    },
    StashDrop {
        stash: String,
        /// The active worktree the UI showed (`activeWorktree`): it runs only there.
        expect_worktree: String,
    },
    StashBranch {
        stash: String,
        name: String,
        /// The active worktree the UI showed (`activeWorktree`): it runs only there.
        expect_worktree: String,
    },
    /// Stages the conflicted files as they are and continues. Refused while a file still
    /// has conflict markers, unless `even_with_markers` (the user saw those files and went
    /// ahead: a line that only looks like a marker must not trap them).
    Continue {
        even_with_markers: bool,
        expect_head: HeadInfo,
        /// The active worktree the UI showed (`activeWorktree`): it runs only there.
        expect_worktree: String,
    },
    /// Aborts what git is stopped in: always the `abort` danger first.
    Abort {
        expect_head: HeadInfo,
        /// The active worktree the UI showed (`activeWorktree`): it runs only there.
        expect_worktree: String,
    },
    /// Leaves out the commit a rebase, cherry-pick or revert is stopped on and goes on with
    /// the next (`<kind> --skip`): the way past a commit that came out empty. A merge has
    /// none to skip. `commit`: the commit it is for (`InProgress.commit`): refused if
    /// git is stopped on another. A rebase skip puts every tracked file back as HEAD has it:
    /// with other changes there, the `skip_discards` danger first.
    Skip {
        expect_head: HeadInfo,
        commit: String,
        /// The active worktree the UI showed (`activeWorktree`): it runs only there.
        expect_worktree: String,
    },
    /// A new linked worktree at `path` (absolute, or relative to the main worktree): a folder
    /// that does not exist yet (its parents are made) or is empty, outside every worktree
    /// and the git dir. Runs from the main worktree; the new one is not made active.
    WorktreeAdd {
        path: String,
        branch: WorktreeBranch,
    },
    /// Removes the linked worktree registered at `path` (`git worktree remove`; never the
    /// main one, never a locked one, never a path git does not list), with
    /// `delete_branch` its branch after it. Work it holds is confirmed first
    /// (`remove_worktree_with_work`, or `remove_worktree_ignored_files` when ignored files
    /// are all there is), and so is a branch that is not merged
    /// (`delete_unmerged_branch_with_worktree`), in one confirmation. Runs from the main
    /// worktree; if `path` is the active worktree, the main one becomes active first.
    WorktreeRemove {
        path: String,
        delete_branch: bool,
        /// The branch and commit the dialog showed for it: the worktree there must still be
        /// on them, else nothing is deleted.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        expect_head: Option<HeadInfo>,
    },
    /// Forgets the worktrees git calls prunable (their folders are gone):
    /// `git worktree prune`. (No fields; braced, so that unknown fields are refused.)
    WorktreePrune {},
    /// Commits exactly `paths` (relative to the worktree, as `worktree_files` lists them;
    /// either side of a rename stands for both) as they are in the working tree in the
    /// operation's turn, with `message`, on the branch checked out; then, with `push`, pushes
    /// that branch to the branch of the same name on its remote. Other changes,
    /// staged or not, are left as they are. While a merge with no conflicts left is in
    /// progress, it concludes the merge, and `paths` must then be every changed file.
    /// With `empty`, `paths` must be empty: a commit that changes nothing
    /// (`git commit --allow-empty`), whatever is changed or staged; not while a merge is
    /// concluded. With `amend`, the commit takes the place of the one HEAD is at (its
    /// changes and `paths`' together, with `message`; `paths` may then be empty, which
    /// changes the message alone): not with `push` or `empty`, not while a merge is concluded,
    /// and only once the `rewrite_pushed` danger is confirmed when a remote has that commit.
    Commit {
        paths: Vec<String>,
        message: String,
        push: bool,
        empty: bool,
        amend: bool,
        expect_head: HeadInfo,
        /// The active worktree the UI showed (`activeWorktree`): it runs only there.
        expect_worktree: String,
    },
    /// Gives commit `hash` the message `message`. The commit is one of the branch checked
    /// out (or of the detached HEAD), with no merge after it: it and the commits after it are
    /// made again (same changes, authors and dates), and the branch moved to them. Files and
    /// the staging area are not touched. Asks first (`rewrite_pushed`) when a remote has the
    /// commit.
    EditMessage {
        hash: String,
        message: String,
        expect_head: HeadInfo,
        /// The active worktree the UI showed (`activeWorktree`): it runs only there.
        expect_worktree: String,
    },
    /// Makes commit `hash` and the commit before it one commit, with `message` and the
    /// earlier one's author and date. Where it applies and what it touches: as
    /// `edit_message`; neither of the two may be a merge.
    SquashCommit {
        hash: String,
        message: String,
        expect_head: HeadInfo,
        /// The active worktree the UI showed (`activeWorktree`): it runs only there.
        expect_worktree: String,
    },
    /// Swaps commit `hash` with the commit after it (`up`) or before it. Where it applies
    /// and what it touches: as `edit_message`; neither of the two may be a merge, and it is
    /// refused when the two change the same lines.
    MoveCommit {
        hash: String,
        up: bool,
        expect_head: HeadInfo,
        /// The active worktree the UI showed (`activeWorktree`): it runs only there.
        expect_worktree: String,
    },
    /// Discards the uncommitted changes of `paths` (relative to the worktree, as
    /// `worktree_files` lists them; either side of a rename stands for both): a changed or
    /// deleted file is as HEAD has it again, a new one is removed. Only once the
    /// `discard_changes` danger is confirmed. What is discarded is kept in a commit no branch
    /// has, which the outcome's Undo puts back.
    Discard {
        paths: Vec<String>,
        /// The active worktree the UI showed (`activeWorktree`): it runs only there.
        expect_worktree: String,
    },
    /// Takes back what an operation did, as its outcome's `undo` hint describes it; refused
    /// when the repository is no longer as that operation left it.
    Undo {
        undo: Undo,
        /// The active worktree the UI showed (`activeWorktree`): it runs only there.
        expect_worktree: String,
    },
    /// Removes the active worktree's stale `index.lock`: only one at least 10 minutes
    /// old, while no git of the app's runs for the repository, a regular file, and only once
    /// the `remove_index_lock` danger is confirmed with its token (the file as seen).
    RemoveIndexLock {
        /// The active worktree the UI showed (`activeWorktree`): it runs only there.
        expect_worktree: String,
    },
    /// Opens a pull request of `branch` into `base`, a branch on remote `base_remote` (the
    /// base repository; `None`: the one `pr_suggest` names), through `gh`, with `title` (one
    /// line) and `body` (any text), as a draft with `draft`. The branch is pushed first
    /// when its namesake on its remote is missing or behind. Uses no working directory (runs
    /// from the main worktree). With `compare_page` (the Pull request tab said gh cannot make
    /// it, and showed no form), the branch is only pushed and the outcome is GitHub's compare page:
    /// gh is never run, even if it can be by now.
    PrCreate {
        branch: String,
        base: String,
        #[serde(default)]
        base_remote: Option<String>,
        title: String,
        body: String,
        draft: bool,
        compare_page: bool,
    },
    /// Replies `body` (any text but blank) in review thread `thread_id` (its GraphQL node id,
    /// `PrThread.id`) of pull request `number`, through `gh api graphql`
    /// (`addPullRequestReviewThreadReply`), the query and its variables on gh's stdin.
    /// Runs from the main worktree, on the repository `pr_details` reads.
    PrReply {
        number: u32,
        thread_id: String,
        body: String,
    },
    /// Resolves (`resolved`) or unresolves review thread `thread_id` of pull request `number`
    /// through `gh api graphql` (`resolveReviewThread`, `unresolveReviewThread`).
    PrResolve {
        number: u32,
        thread_id: String,
        resolved: bool,
    },
    /// Adds `body` (any text but blank) to pull request `number`'s conversation: `gh pr comment
    /// <number> --repo <repo> --body-file -`, the body on gh's stdin.
    PrComment {
        number: u32,
        body: String,
    },
    /// Makes repository `owner/name` on GitHub host `host` for this repository, which has no
    /// remote named `origin`, private or public, with `description` (empty: none), through `gh
    /// repo create <owner>/<name> --private|--public [--description=<text>] --source=. --remote
    /// origin` in the main worktree; then, with `push` (the branch the user saw checked out),
    /// pushes that branch to `origin` with its upstream set, as Publish does, unless it has no
    /// commit yet. The only way gg adds a remote, and only on the user's click.
    RepoCreate {
        host: String,
        owner: String,
        name: String,
        private: bool,
        #[serde(default)]
        description: String,
        #[serde(default)]
        push: Option<String>,
    },
}

/// What a new worktree checks out: an existing local branch, a new branch made at a commit
/// (full hash), or a commit, detached (full hash). Serialized as `{existing}`,
/// `{create, at}` or `{detach}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum WorktreeBranch {
    Existing { existing: String },
    Create { create: String, at: String },
    Detach { detach: String },
}

/// What `worktree_default_path` suggests for a new worktree: the first free path the
/// worktree pattern gives (`-2`, `-3`… added on collisions), and whether that folder exists
/// (empty, so usable).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorktreePath {
    pub path: String,
    pub exists: bool,
}

impl OpRequest {
    /// Whether the request runs from the main worktree whichever is active: the worktree
    /// operations, which name the worktree they are about, the pull request ones
    /// (`pr_create`, `pr_reply`, `pr_resolve`, `pr_comment`), which need none, and
    /// `repo_create`, which is about the whole repository.
    pub fn runs_in_main(&self) -> bool {
        matches!(
            self,
            Self::WorktreeAdd { .. }
                | Self::WorktreeRemove { .. }
                | Self::WorktreePrune {}
                | Self::PrCreate { .. }
                | Self::PrReply { .. }
                | Self::PrResolve { .. }
                | Self::PrComment { .. }
                | Self::RepoCreate { .. }
        )
    }

    /// The active worktree the request was asked for in, for a request that runs in one.
    pub fn expect_worktree(&self) -> Option<&str> {
        match self {
            Self::CheckoutBranch {
                expect_worktree, ..
            }
            | Self::CheckoutRemote {
                expect_worktree, ..
            }
            | Self::CheckoutCommit {
                expect_worktree, ..
            }
            | Self::CreateBranch {
                expect_worktree, ..
            }
            | Self::RenameBranch {
                expect_worktree, ..
            }
            | Self::DeleteBranch {
                expect_worktree, ..
            }
            | Self::Merge {
                expect_worktree, ..
            }
            | Self::Rebase {
                expect_worktree, ..
            }
            | Self::CherryPick {
                expect_worktree, ..
            }
            | Self::Revert {
                expect_worktree, ..
            }
            | Self::Reset {
                expect_worktree, ..
            }
            | Self::CreateTag {
                expect_worktree, ..
            }
            | Self::Pull {
                expect_worktree, ..
            }
            | Self::StashSave {
                expect_worktree, ..
            }
            | Self::StashApply {
                expect_worktree, ..
            }
            | Self::StashPop {
                expect_worktree, ..
            }
            | Self::StashDrop {
                expect_worktree, ..
            }
            | Self::StashBranch {
                expect_worktree, ..
            }
            | Self::Continue {
                expect_worktree, ..
            }
            | Self::Abort {
                expect_worktree, ..
            }
            | Self::Skip {
                expect_worktree, ..
            }
            | Self::Commit {
                expect_worktree, ..
            }
            | Self::EditMessage {
                expect_worktree, ..
            }
            | Self::SquashCommit {
                expect_worktree, ..
            }
            | Self::MoveCommit {
                expect_worktree, ..
            }
            | Self::Discard {
                expect_worktree, ..
            }
            | Self::Undo {
                expect_worktree, ..
            }
            | Self::RemoveIndexLock { expect_worktree } => Some(expect_worktree),
            Self::DeleteTag { .. }
            | Self::PushTag { .. }
            | Self::Push { .. }
            | Self::FetchIntoLocal { .. }
            | Self::DeleteRemoteBranch { .. }
            | Self::WorktreeAdd { .. }
            | Self::WorktreeRemove { .. }
            | Self::WorktreePrune {}
            | Self::PrCreate { .. }
            | Self::PrReply { .. }
            | Self::PrResolve { .. }
            | Self::PrComment { .. }
            | Self::RepoCreate { .. } => None,
        }
    }

    /// Mutable [`OpRequest::expect_worktree`] (tests fill it in as the UI would).
    pub fn expect_worktree_mut(&mut self) -> Option<&mut String> {
        match self {
            Self::CheckoutBranch {
                expect_worktree, ..
            }
            | Self::CheckoutRemote {
                expect_worktree, ..
            }
            | Self::CheckoutCommit {
                expect_worktree, ..
            }
            | Self::CreateBranch {
                expect_worktree, ..
            }
            | Self::RenameBranch {
                expect_worktree, ..
            }
            | Self::DeleteBranch {
                expect_worktree, ..
            }
            | Self::Merge {
                expect_worktree, ..
            }
            | Self::Rebase {
                expect_worktree, ..
            }
            | Self::CherryPick {
                expect_worktree, ..
            }
            | Self::Revert {
                expect_worktree, ..
            }
            | Self::Reset {
                expect_worktree, ..
            }
            | Self::CreateTag {
                expect_worktree, ..
            }
            | Self::Pull {
                expect_worktree, ..
            }
            | Self::StashSave {
                expect_worktree, ..
            }
            | Self::StashApply {
                expect_worktree, ..
            }
            | Self::StashPop {
                expect_worktree, ..
            }
            | Self::StashDrop {
                expect_worktree, ..
            }
            | Self::StashBranch {
                expect_worktree, ..
            }
            | Self::Continue {
                expect_worktree, ..
            }
            | Self::Abort {
                expect_worktree, ..
            }
            | Self::Skip {
                expect_worktree, ..
            }
            | Self::Commit {
                expect_worktree, ..
            }
            | Self::EditMessage {
                expect_worktree, ..
            }
            | Self::SquashCommit {
                expect_worktree, ..
            }
            | Self::MoveCommit {
                expect_worktree, ..
            }
            | Self::Discard {
                expect_worktree, ..
            }
            | Self::Undo {
                expect_worktree, ..
            }
            | Self::RemoveIndexLock { expect_worktree } => Some(expect_worktree),
            Self::DeleteTag { .. }
            | Self::PushTag { .. }
            | Self::Push { .. }
            | Self::FetchIntoLocal { .. }
            | Self::DeleteRemoteBranch { .. }
            | Self::WorktreeAdd { .. }
            | Self::WorktreeRemove { .. }
            | Self::WorktreePrune {}
            | Self::PrCreate { .. }
            | Self::PrReply { .. }
            | Self::PrResolve { .. }
            | Self::PrComment { .. }
            | Self::RepoCreate { .. } => None,
        }
    }
}

/// A danger the user confirmed: its kind and the token it came with (see [`Danger`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Confirmed {
    pub kind: DangerKind,
    pub token: Option<String>,
}

impl From<&Danger> for Confirmed {
    fn from(danger: &Danger) -> Self {
        Self {
            kind: danger.kind,
            token: danger.token.clone(),
        }
    }
}

/// A dangerous effect an operation runs only once confirmed. Serialized snake_case.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DangerKind {
    ForcePush,
    HardReset,
    DeleteUnmergedBranch,
    DeleteRemoteBranch,
    DropStash,
    /// Aborting what git is stopped in puts back what it changed, the user's resolutions too.
    Abort,
    /// Skipping a rebase's commit puts every tracked file back as HEAD has it: changes made
    /// since it stopped go too.
    SkipDiscards,
    /// Removing a worktree that holds work (uncommitted changes, untracked files, a detached
    /// HEAD's commits on no branch, tag or remote, something in progress): changed or
    /// untracked files are removed with `--force`. Red.
    RemoveWorktreeWithWork,
    /// Removing a worktree whose only work is ignored files, which git deletes with it
    /// without asking. An ordinary confirmation, not red.
    RemoveWorktreeIgnoredFiles,
    /// Deleting, after its worktree, a branch that `branch -d` would refuse. Red.
    DeleteUnmergedBranchWithWorktree,
    /// Pruning forgets the worktree entries whose folders are gone (one on a disconnected
    /// drive too). An ordinary confirmation, not red.
    PruneWorktrees,
    /// Pruning, when an entry to forget is a detached HEAD with commits on no branch, tag or
    /// remote: they are lost with it. Red.
    PruneWorktreesLosesCommits,
    /// Removing a stale `index.lock`: another git or an editor may still be using the
    /// repository. Red; its token is the file as seen (path, modification time, size).
    RemoveIndexLock,
    /// Changing a commit a remote has already (amend, edit message, squash, move): the
    /// branch then needs a force push, and whoever has the commit has to catch up. Red; its
    /// token is the commit HEAD is at and the remote branch that has the commit.
    RewritePushed,
    /// Discarding files' uncommitted changes. Red; its token is the files as seen.
    DiscardChanges,
}

/// What would be lost, said plainly, for the confirmation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Danger {
    pub kind: DangerKind,
    pub message: String,
    pub detail: Option<String>,
    /// The state the message was worked out from: `force_push`, the remote-tracking
    /// commit (empty without one), which is the lease git checks, and the local tip pushed,
    /// on two lines; `delete_remote_branch`, the remote-tracking commit (`null` without one),
    /// which is also the lease; `hard_reset`, HEAD and the files it would discard (names,
    /// sizes and times);
    /// `delete_unmerged_branch`, the branch's tip; `drop_stash`, the stash's commit;
    /// `abort`, what is stopped and HEAD; `skip_discards`, HEAD and the files whose changes go;
    /// `remove_worktree_with_work` and `remove_worktree_ignored_files`, the worktree's HEAD,
    /// what is in progress there, and hashes of its status, of its lost commits and of its
    /// ignored files (names, sizes and times); `delete_unmerged_branch_with_worktree`, the branch's tip;
    /// `prune_worktrees` and `prune_worktrees_loses_commits`, the entries and their HEADs.
    /// Confirming sends it back with its kind; if it no
    /// longer matches, the core asks again, with the state as it is then.
    pub token: Option<String>,
}

/// A follow-up the outcome's notice offers. Serialized with its name in `kind`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum OpHint {
    /// Push `branch` to the branch of the same name on `remote` (offered only when that is
    /// its upstream, or it has none).
    Push {
        branch: String,
        remote: String,
    },
    Fetch,
    Pull {
        branch: String,
    },
    /// Force push `branch` to where the rejected push went: `to` on `remote`, or the branch
    /// of the same name there.
    ForcePush {
        branch: String,
        remote: String,
        to: Option<String>,
    },
    ChoosePullMode {
        branch: String,
    },
    /// Skip the commit being applied (`OpRequest::Skip`), `commit`: continuing it came out
    /// empty.
    Skip {
        commit: String,
    },
    /// Make the worktree at `worktree` the active one: the branch the operation needed is
    /// checked out there.
    MakeActive {
        worktree: String,
    },
    /// Open `url` (an `https://` page: a pull request, or the host's compare page) in the
    /// browser; `label` names the button.
    OpenUrl {
        url: String,
        label: String,
    },
    /// Remove the stale lock file `path` of the staging area of worktree `worktree`
    /// (`OpRequest::RemoveIndexLock`, which asks to confirm first).
    RemoveIndexLock {
        path: String,
        worktree: String,
    },
    /// Take back what the operation did (`OpRequest::Undo` with `undo`).
    Undo {
        undo: Undo,
    },
}

/// What taking an operation back does. Each is refused, running nothing, when the
/// repository is no longer as the operation left it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "what",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Undo {
    /// Puts local branch `branch` (`None`: the detached HEAD) back at commit `before`, when
    /// it is checked out and still at `after`.
    Head {
        before: String,
        after: String,
        how: UndoHow,
        branch: Option<String>,
    },
    /// Makes local branch `name` again at commit `hash`, following `upstream` (a remote
    /// branch, "origin/x") when it had one.
    Branch {
        name: String,
        hash: String,
        upstream: Option<String>,
    },
    /// Puts the dropped stash whose commit is `hash` back in the list, with `message`.
    Stash { hash: String, message: String },
    /// Puts discarded changes back: those kept in commit `kept`.
    Discard { kept: String },
}

/// How [`Undo::Head`] moves HEAD back. Serialized lowercase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UndoHow {
    /// Only the branch moves; files and the staging area stay as they are (a commit, an
    /// amend, a history edit, a soft reset).
    Soft,
    /// The branch moves and the staging area follows; files stay (a mixed reset).
    Mixed,
    /// The branch moves and the files follow; uncommitted changes are kept, and it is
    /// refused where they are in the way (a merge, a pull, a rebase, a cherry-pick, a revert,
    /// a hard reset).
    Keep,
}

/// How an operation ended. Serialized snake_case.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpStatus {
    Done,
    /// git stopped on conflicts (not a failure); `snapshot.inProgress` is set.
    Stopped,
    Failed,
    /// Nothing ran: the dangers listed need confirming first.
    NeedsConfirmation,
}

/// A piece of a notice's line: text, or a name the UI sets off (a branch, a remote branch, a
/// tag, a commit, a stash) or a path (shown from the home folder, `~/…`). Serialized as
/// `{"text": …}`, `{"ref": …}` or `{"path": …}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Part {
    Text(String),
    Ref(String),
    Path(String),
}

/// What an outcome's notice says: a short headline (what happened) and, when there is one, a
/// quieter line under it (the one detail worth having, or what to do next). Built by
/// [`crate::notice`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Notice {
    pub title: Vec<Part>,
    /// Empty when there is nothing more to say.
    pub note: Vec<Part>,
}

/// The result of `run_op`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpOutcome {
    pub op_id: u64,
    pub status: OpStatus,
    /// What the operation is, for people: "Create branch feature/x".
    pub title: String,
    /// The notice as one plain sentence (headline, then the line under it): for a dialog or a
    /// panel that shows it in place, and for what is read out.
    pub message: String,
    /// The notice, its names set off.
    pub notice: Notice,
    /// git's own output, on failure.
    pub detail: Option<String>,
    /// Command-log ids of the operation's first and last write (0, 0 if none ran).
    pub log_from: u64,
    pub log_to: u64,
    /// Non-empty only for `needs_confirmation`.
    pub dangers: Vec<Danger>,
    pub hints: Vec<OpHint>,
    /// `worktree_add`: the worktree it made (its path as the snapshot lists it), so the UI
    /// can act on exactly that one; else `None`.
    pub created: Option<String>,
    /// `commit`: the commit it made (its full hash), whatever came after it (a push that
    /// failed, a Stop, a hook's complaint, trouble updating the staging area); else `None`.
    pub committed: Option<String>,
    /// A refusal about one field of the form the request came from (`worktree_add`: the
    /// location, or the new branch's name), so the form can show it there; else `None`.
    pub field: Option<InputField>,
    /// The repository after the operation and its refresh. After a pull or a fetch into a
    /// local branch it may still be the state before the log reload has caught up; a
    /// `repo-changed` with a higher `seq` follows.
    pub snapshot: RepoSnapshot,
}

/// A field of a form a request came from, which a refusal or error is about. Serialized
/// lowercase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InputField {
    /// Where a new worktree goes.
    Location,
    /// The new branch's name (a new repository's, for `repo_create`).
    Name,
    /// The account a new repository is made under (`repo_create`).
    Owner,
}

/// A recently opened repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Recent {
    /// The main worktree.
    pub path: String,
    /// File name of `path`.
    pub name: String,
    /// Unix milliseconds.
    pub last_opened_ms: i64,
}

/// The open tabs, to restore on the next start.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    /// Root paths of the open repositories, in tab order.
    pub tabs: Vec<String>,
    /// Root path of the active tab.
    pub active: Option<String>,
}

/// Everything the UI needs at start, apart from repositories.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppState {
    /// Most recent first.
    pub recents: Vec<Recent>,
    pub session: Session,
    pub settings: Settings,
    /// A folder the app was asked to open at launch (command line or `GG_OPEN`).
    pub launch_path: Option<String>,
    /// The user's home folder, so the UI can show paths as `~/...`.
    pub home_dir: Option<String>,
    /// The folder clones go into when the settings name none (`~/Developer` on macOS,
    /// `~/Projects` elsewhere); `None` without a home folder.
    pub clone_dir_default: Option<String>,
    /// Why settings and the session are not being saved (the settings file exists but could
    /// not be read); `None` when they are. `reset_settings` moves the file aside.
    pub settings_problem: Option<String>,
    /// The file settings are kept in (`state.json` in the config folder; it may not exist
    /// until something is saved).
    pub settings_file: String,
    /// Why the git found is too old for the app (older than 2.36), said once; `None` when it
    /// is new enough or could not be read.
    pub git_problem: Option<String>,
    /// The `gg` terminal command.
    pub cli: CliState,
    /// gg's version ("0.1.0").
    pub version: String,
}

/// The `gg` terminal command: where it is installed, what in the user's shell would win over
/// it, and where it can be installed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CliState {
    /// The `gg` command that is gg's, first found on the login `PATH`: a launcher the app
    /// wrote, or a link to one (see `link`); `None` when there is none.
    pub installed: Option<String>,
    /// `installed` is a link to gg's launcher, made outside the app (by Homebrew, or by
    /// someone the app cannot tell), which the app never replaces or removes; `None` when it
    /// is a launcher the app wrote (or there is none).
    pub link: Option<CliLink>,
    /// What the login shell runs for `gg` instead of the launcher (an alias, a function, a
    /// program earlier on `PATH`), as the shell describes it; `None` when nothing, or not
    /// known (yet).
    pub shadowed_by: Option<String>,
    /// The folders the launcher can be written to, best first: on the login `PATH`,
    /// writable, not inside a repository.
    pub candidates: Vec<String>,
    /// What `shadowed_by` is when it is an alias or a function (what a line of gg's can turn
    /// off); `None` for a program, anything else, or nothing.
    pub shadow_conflict: Option<crate::shell_line::Conflict>,
    /// gg can turn off what shadows the command, with one line at the end of a start-up file
    /// (see [`crate::shell_line`]), if the user asks: the shell's `gg` is an alias or a
    /// function of zsh or bash, and that line is not there yet. `None` otherwise.
    pub turn_off: Option<TurnOff>,
    /// The start-up file holding a line gg added to turn off the shell's `gg`; `None` when
    /// there is none.
    pub shell_line: Option<String>,
}

/// What a line gg may add would turn off (see [`CliState::turn_off`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnOff {
    /// The shell's `gg`: an alias or a function.
    pub conflict: crate::shell_line::Conflict,
    /// The start-up file the line would go at the end of.
    pub file: String,
}

/// What asking gg to turn off the shell's `gg` did (`install_cli` with `turnOff`,
/// `turn_off_shell_gg`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShellLineAdded {
    /// The start-up file the line went in, or was to go in.
    pub file: String,
    pub conflict: crate::shell_line::Conflict,
    /// The line was added now; false when it was there already, or `problem` stopped it.
    pub added: bool,
    /// Why it could not be added (nothing was written); `None` when the line is in the file.
    pub problem: Option<String>,
    /// The login shell answered when asked again after: `CliState::shadowed_by` says whether
    /// the line worked. False when it could not be asked, or did not answer.
    pub checked: bool,
}

/// What taking gg's line out of the start-up files did (`remove_shell_line`, and
/// `uninstall_cli`, which does it too).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShellLineRemoved {
    /// The files a line of gg's was taken out of (none when there was none).
    pub line_removed_from: Vec<String>,
    /// Why a line could not be taken out, or a line marked as gg's was left alone (changed
    /// since); `None` when nothing stands in the way.
    pub line_problem: Option<String>,
}

/// Who made the link that is the `gg` command (see [`CliState::link`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CliLink {
    /// A Homebrew cask: the link is in a Homebrew prefix's `bin` and leads to the launcher
    /// inside the app bundle.
    Homebrew,
    /// Someone the app cannot tell.
    Other,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::EdgeHalf;
    use serde_json::{Value, json};

    #[test]
    fn app_state_shape() {
        let state = AppState {
            recents: vec![Recent {
                path: "/r".into(),
                name: "r".into(),
                last_opened_ms: 5,
            }],
            session: Session {
                tabs: vec!["/r".into()],
                active: None,
            },
            settings: Settings::default(),
            launch_path: Some("/l".into()),
            home_dir: Some("/h".into()),
            clone_dir_default: Some("/h/Developer".into()),
            settings_problem: None,
            settings_file: "/c/state.json".into(),
            git_problem: None,
            cli: CliState {
                installed: Some("/b/gg".into()),
                link: Some(CliLink::Homebrew),
                shadowed_by: None,
                candidates: vec!["/b".into()],
                shadow_conflict: None,
                turn_off: Some(TurnOff {
                    conflict: crate::shell_line::Conflict::Alias,
                    file: "/h/.zshrc".into(),
                }),
                shell_line: None,
            },
            version: "0.1.0".into(),
        };
        let v = serde_json::to_value(&state).unwrap();
        assert_eq!(
            v,
            json!({
                "recents": [{"path": "/r", "name": "r", "lastOpenedMs": 5}],
                "session": {"tabs": ["/r"], "active": null},
                "settings": {"theme": "system", "fetchIntervalSecs": 300, "editorCommand": null,
                             "terminalCommand": null, "worktreePattern": "../{repo}.worktrees/{branch}",
                             "dateFormat": "standard", "checkForUpdates": true, "countUsage": true,
                             "openPrTabAfterPush": true, "aiTool": "auto", "aiModels": {}, "aiCommitPrompt": null, "aiPrPrompt": null, "aiNoticeSeen": [],
                             "cloneDir": null, "diffWrap": false, "diffSyntax": true},
                "launchPath": "/l",
                "homeDir": "/h",
                "cloneDirDefault": "/h/Developer",
                "settingsProblem": null,
                "settingsFile": "/c/state.json",
                "gitProblem": null,
                "cli": {"installed": "/b/gg", "link": "homebrew", "shadowedBy": null,
                        "candidates": ["/b"],
                        "shadowConflict": null,
                        "turnOff": {"conflict": "alias", "file": "/h/.zshrc"},
                        "shellLine": null},
                "version": "0.1.0"
            })
        );
        assert_eq!(serde_json::from_value::<AppState>(v).unwrap(), state);
        assert_eq!(serde_json::to_value(Theme::Dark).unwrap(), "dark");
        for (format, text) in [
            (DateFormat::Standard, "standard"),
            (DateFormat::Relative, "relative"),
            (DateFormat::Iso, "iso"),
            (DateFormat::Locale, "locale"),
        ] {
            assert_eq!(serde_json::to_value(format).unwrap(), text);
        }
    }

    #[test]
    fn view_options_round_trip_camel_case() {
        let opts = ViewOptions {
            branches: Some(vec!["main".into()]),
            show_remotes: true,
            show_tags: false,
            show_stashes: false,
        };
        let v = serde_json::to_value(&opts).unwrap();
        assert_eq!(
            v,
            json!({"branches": ["main"], "showRemotes": true, "showTags": false,
                   "showStashes": false})
        );
        assert_eq!(serde_json::from_value::<ViewOptions>(v).unwrap(), opts);
        // Without `showStashes` (a UI from before stashes): shown.
        let all: ViewOptions = serde_json::from_value(
            json!({"branches": null, "showRemotes": false, "showTags": true}),
        )
        .unwrap();
        assert_eq!(all.branches, None);
        assert!(all.show_stashes);
    }

    /// Every request parses from the JSON the UI sends, and unknown fields are refused.
    #[test]
    fn op_requests_parse_from_the_boundary_shapes() {
        let cases = [
            json!({"op": "checkout_branch", "branch": "b", "fastForward": true, "expectWorktree": "/w"}),
            json!({"op": "checkout_remote", "remoteBranch": "origin/b", "localName": "b", "expectWorktree": "/w"}),
            json!({"op": "checkout_commit", "hash": "h", "expectWorktree": "/w"}),
            json!({"op": "create_branch", "name": "n", "at": "h", "checkout": false, "expectWorktree": "/w"}),
            json!({"op": "rename_branch", "branch": "b", "newName": "c", "expectWorktree": "/w"}),
            json!({"op": "delete_branch", "branch": "b", "expectWorktree": "/w"}),
            json!({"op": "merge", "target": {"kind": "remote", "name": "origin/x"},
                   "noFf": true, "squash": false, "noCommit": false, "expectHead": {"branch": "main", "hash": null}, "expectWorktree": "/w"}),
            json!({"op": "rebase", "onto": "main", "expectHead": {"branch": "main", "hash": null}, "expectWorktree": "/w"}),
            json!({"op": "cherry_pick", "hash": "h", "mainline": 1, "noCommit": true, "expectHead": {"branch": "main", "hash": null}, "expectWorktree": "/w"}),
            json!({"op": "revert", "hash": "h", "mainline": null, "expectHead": {"branch": "main", "hash": null}, "expectWorktree": "/w"}),
            json!({"op": "reset", "hash": "h", "mode": "hard", "expectHead": {"branch": "main", "hash": null}, "expectWorktree": "/w"}),
            json!({"op": "create_tag", "name": "v1", "hash": "h", "message": null, "expectWorktree": "/w"}),
            json!({"op": "delete_tag", "name": "v1", "remote": "origin"}),
            json!({"op": "push_tag", "name": "v1", "remote": "origin"}),
            json!({"op": "push", "branch": "b", "remote": "origin", "to": "main",
                   "force": true}),
            json!({"op": "pull", "branch": "b", "mode": "default",
                   "expectHead": {"branch": null, "hash": "h"}, "expectWorktree": "/w"}),
            json!({"op": "fetch_into_local", "remoteBranch": "origin/b", "localName": "b"}),
            json!({"op": "delete_remote_branch", "remote": "origin", "branch": "b"}),
            json!({"op": "stash_save", "message": "m", "includeUntracked": true, "paths": [], "expectWorktree": "/w"}),
            json!({"op": "stash_save", "message": null, "includeUntracked": false, "paths": ["a b", "-x"], "expectWorktree": "/w"}),
            json!({"op": "stash_apply", "stash": "h", "expectHead": {"branch": "main", "hash": "a"}, "expectWorktree": "/w"}),
            json!({"op": "stash_pop", "stash": "h", "expectHead": {"branch": "main", "hash": "a"}, "expectWorktree": "/w"}),
            json!({"op": "stash_drop", "stash": "h", "expectWorktree": "/w"}),
            json!({"op": "stash_branch", "stash": "h", "name": "n", "expectWorktree": "/w"}),
            json!({"op": "continue", "evenWithMarkers": true, "expectHead": {"branch": "main", "hash": null}, "expectWorktree": "/w"}),
            json!({"op": "abort", "expectHead": {"branch": "main", "hash": null}, "expectWorktree": "/w"}),
            json!({"op": "skip", "expectHead": {"branch": "main", "hash": null}, "commit": "h", "expectWorktree": "/w"}),
            json!({"op": "worktree_add", "path": "/w", "branch": {"existing": "b"}}),
            json!({"op": "worktree_add", "path": "../w", "branch": {"create": "b", "at": "h"}}),
            json!({"op": "worktree_add", "path": "/w", "branch": {"detach": "h"}}),
            json!({"op": "worktree_remove", "path": "/w", "deleteBranch": true}),
            json!({"op": "worktree_remove", "path": "/w", "deleteBranch": false,
                   "expectHead": {"branch": null, "hash": "abc"}}),
            json!({"op": "worktree_prune"}),
            json!({"op": "commit", "paths": ["a b", "-x"], "message": "m", "push": true,
                   "empty": false, "amend": false, "expectHead": {"branch": "main", "hash": null},
                   "expectWorktree": "/w"}),
            json!({"op": "commit", "paths": [], "message": "m", "push": false, "empty": true, "amend": false,
                   "expectHead": {"branch": "main", "hash": null}, "expectWorktree": "/w"}),
            json!({"op": "commit", "paths": [], "message": "m", "push": false, "empty": false, "amend": true,
                   "expectHead": {"branch": "main", "hash": "a"}, "expectWorktree": "/w"}),
            json!({"op": "edit_message", "hash": "h", "message": "m",
                   "expectHead": {"branch": "main", "hash": "a"}, "expectWorktree": "/w"}),
            json!({"op": "squash_commit", "hash": "h", "message": "m",
                   "expectHead": {"branch": "main", "hash": "a"}, "expectWorktree": "/w"}),
            json!({"op": "move_commit", "hash": "h", "up": true,
                   "expectHead": {"branch": null, "hash": "a"}, "expectWorktree": "/w"}),
            json!({"op": "discard", "paths": ["a b", "-x"], "expectWorktree": "/w"}),
            json!({"op": "undo", "undo": {"what": "head", "before": "a", "after": "b", "how": "soft", "branch": "main"}, "expectWorktree": "/w"}),
            json!({"op": "undo", "undo": {"what": "head", "before": "a", "after": "b", "how": "keep", "branch": null}, "expectWorktree": "/w"}),
            json!({"op": "undo", "undo": {"what": "branch", "name": "n", "hash": "h", "upstream": "origin/n"}, "expectWorktree": "/w"}),
            json!({"op": "undo", "undo": {"what": "branch", "name": "n", "hash": "h", "upstream": null}, "expectWorktree": "/w"}),
            json!({"op": "undo", "undo": {"what": "stash", "hash": "h", "message": "On main: m"}, "expectWorktree": "/w"}),
            json!({"op": "undo", "undo": {"what": "discard", "kept": "h"}, "expectWorktree": "/w"}),
            json!({"op": "pr_create", "branch": "b", "base": "main", "baseRemote": "up",
                   "title": "t", "body": "x\ny", "draft": true, "comparePage": false}),
            json!({"op": "pr_create", "branch": "b", "base": "main", "baseRemote": null,
                   "title": "t", "body": "x\ny", "draft": true, "comparePage": true}),
        ];
        for case in cases {
            let request: OpRequest =
                serde_json::from_value(case.clone()).unwrap_or_else(|e| panic!("{case}: {e}"));
            assert_eq!(serde_json::to_value(&request).unwrap(), case);
        }
        assert_eq!(
            serde_json::from_value::<OpRequest>(
                json!({"op": "reset", "hash": "h", "mode": "keep", "expectHead": {"branch": "main", "hash": null}, "expectWorktree": "/w"})
            )
            .ok(),
            None
        );
        assert_eq!(
            serde_json::from_value::<OpRequest>(
                json!({"op": "delete_branch", "branch": "b", "force": true, "expectWorktree": "/w"})
            )
            .ok(),
            None,
            "unknown fields are refused"
        );
        assert_eq!(
            serde_json::from_value::<OpRequest>(json!({"op": "gc"})).ok(),
            None
        );
        // A request that runs in a working directory says which worktree it was asked for.
        assert_eq!(
            serde_json::from_value::<OpRequest>(json!({"op": "delete_branch", "branch": "b"})).ok(),
            None
        );
        assert_eq!(
            serde_json::from_value::<OpRequest>(
                json!({"op": "push_tag", "name": "v1", "remote": "o", "expectWorktree": "/w"})
            )
            .ok(),
            None,
            "only those that run in one"
        );
        // The worktree operations name their target and run from the main worktree.
        for bad in [
            json!({"op": "worktree_prune", "expectWorktree": "/w"}),
            json!({"op": "worktree_remove", "path": "/w", "deleteBranch": false, "expectWorktree": "/w"}),
            json!({"op": "worktree_remove", "path": "/w"}),
            json!({"op": "worktree_add", "path": "/w", "branch": {"existing": "b", "at": "h"}}),
            json!({"op": "worktree_add", "path": "/w", "branch": {"create": "b"}}),
            json!({"op": "worktree_add", "path": "/w", "branch": "b"}),
            // A commit says where and on which HEAD it was asked for.
            json!({"op": "commit", "paths": ["a"], "message": "m", "push": false, "empty": false, "amend": false, "expectHead": {"branch": "main", "hash": null}}),
            json!({"op": "commit", "paths": ["a"], "message": "m", "push": false, "empty": false, "amend": false, "expectWorktree": "/w"}),
            json!({"op": "commit", "paths": ["a"], "message": "m", "empty": false, "amend": false, "expectHead": {"branch": "main", "hash": null}, "expectWorktree": "/w"}),
            // An undo is one of the known kinds, with nothing more.
            json!({"op": "undo", "undo": {"what": "head", "before": "a", "after": "b", "how": "hard"}, "expectWorktree": "/w"}),
            json!({"op": "undo", "undo": {"what": "head", "before": "a", "after": "b", "how": "soft", "force": true}, "expectWorktree": "/w"}),
            json!({"op": "undo", "undo": {"what": "run", "command": "x"}, "expectWorktree": "/w"}),
        ] {
            assert_eq!(
                serde_json::from_value::<OpRequest>(bad.clone()).ok(),
                None,
                "{bad}"
            );
        }
        // A request on the current branch says which HEAD it was asked for.
        assert_eq!(
            serde_json::from_value::<OpRequest>(
                json!({"op": "reset", "hash": "h", "mode": "hard", "expectWorktree": "/w"})
            )
            .ok(),
            None
        );
        let confirmed = Confirmed {
            kind: DangerKind::Abort,
            token: Some("t".into()),
        };
        let v = serde_json::to_value(&confirmed).unwrap();
        assert_eq!(v, json!({"kind": "abort", "token": "t"}));
        assert_eq!(serde_json::from_value::<Confirmed>(v).unwrap(), confirmed);
    }

    #[test]
    fn op_outcome_shape() {
        let outcome = OpOutcome {
            op_id: 3,
            status: OpStatus::NeedsConfirmation,
            title: "Delete branch x".into(),
            message: "m".into(),
            notice: Notice::text("m"),
            detail: None,
            log_from: 0,
            log_to: 0,
            dangers: vec![Danger {
                kind: DangerKind::DeleteUnmergedBranch,
                message: "x has 2 commits".into(),
                detail: None,
                token: None,
            }],
            hints: vec![
                OpHint::Push {
                    branch: "b".into(),
                    remote: "origin".into(),
                },
                OpHint::Fetch,
                OpHint::Pull { branch: "b".into() },
                OpHint::ForcePush {
                    branch: "b".into(),
                    remote: "origin".into(),
                    to: Some("main".into()),
                },
                OpHint::ChoosePullMode { branch: "b".into() },
                OpHint::OpenUrl {
                    url: "https://github.com/o/r/pull/1".into(),
                    label: "Open pull request".into(),
                },
            ],
            created: Some("/r.worktrees/x".into()),
            committed: None,
            field: None,
            snapshot: RepoSnapshot {
                repo_id: 1,
                name: "r".into(),
                root_path: "/r".into(),
                active_worktree: "/r".into(),
                generation: 1,
                total_rows: 0,
                loading: false,
                max_lane: 0,
                head: HeadInfo::default(),
                branches: vec![],
                remote_branches: vec![],
                branch_tips: vec![],
                remote_branch_tips: vec![],
                remotes: vec![],
                worktrees: vec![],
                status: WorktreeStatus::default(),
                uncommitted_subject: "Uncommitted changes (0)".into(),
                view_options: ViewOptions {
                    branches: None,
                    show_remotes: true,
                    show_tags: true,
                    show_stashes: true,
                },
                fetch: FetchState::default(),
                op: None,
                prs: PrState::default(),
                branch_prs: BTreeMap::new(),
                remote_heads: BTreeMap::new(),
                in_progress: None,
                seq: 0,
            },
        };
        let v = serde_json::to_value(&outcome).unwrap();
        assert_eq!(v["opId"], 3);
        assert_eq!(v["status"], "needs_confirmation");
        assert_eq!(v["logFrom"], 0);
        assert_eq!(v["logTo"], 0);
        assert_eq!(v["detail"], Value::Null);
        assert_eq!(v["notice"], json!({"title": [{"text": "m"}], "note": []}));
        let named = Notice {
            title: vec![Part::Text("Pushed ".into()), Part::Ref("b".into())],
            note: vec![Part::Path("/w".into())],
        };
        assert_eq!(
            serde_json::to_value(&named).unwrap(),
            json!({"title": [{"text": "Pushed "}, {"ref": "b"}], "note": [{"path": "/w"}]})
        );
        assert_eq!(
            v["dangers"],
            json!([{"kind": "delete_unmerged_branch", "message": "x has 2 commits", "detail": null,
                    "token": null}])
        );
        assert_eq!(
            v["hints"],
            json!([
                {"kind": "push", "branch": "b", "remote": "origin"},
                {"kind": "fetch"},
                {"kind": "pull", "branch": "b"},
                {"kind": "force_push", "branch": "b", "remote": "origin", "to": "main"},
                {"kind": "choose_pull_mode", "branch": "b"},
                {"kind": "open_url", "url": "https://github.com/o/r/pull/1", "label": "Open pull request"}
            ])
        );
        assert_eq!(v["created"], "/r.worktrees/x");
        assert_eq!(v["snapshot"]["op"], Value::Null);
        assert_eq!(serde_json::from_value::<OpOutcome>(v).unwrap(), outcome);
        for (status, name) in [
            (OpStatus::Done, "done"),
            (OpStatus::Stopped, "stopped"),
            (OpStatus::Failed, "failed"),
        ] {
            assert_eq!(serde_json::to_value(status).unwrap(), name);
        }
        for (kind, name) in [
            (DangerKind::ForcePush, "force_push"),
            (DangerKind::HardReset, "hard_reset"),
            (DangerKind::DeleteRemoteBranch, "delete_remote_branch"),
            (DangerKind::DropStash, "drop_stash"),
            (DangerKind::Abort, "abort"),
        ] {
            assert_eq!(serde_json::to_value(kind).unwrap(), name);
        }
        for (kind, name) in [
            (InProgressKind::Merge, "merge"),
            (InProgressKind::Rebase, "rebase"),
            (InProgressKind::Revert, "revert"),
        ] {
            assert_eq!(serde_json::to_value(kind).unwrap(), name);
        }
        assert_eq!(serde_json::to_value(RefKind::Stash).unwrap(), "stash");
        assert_eq!(serde_json::to_value(RowKind::Stash).unwrap(), "stash");
        assert_eq!(
            serde_json::to_value(RepoPrefs::default()).unwrap(),
            json!({"mergeNoFf": true, "activeWorktree": null, "sidePanel": true, "prBases": {}})
        );
        let suggestion = PrSuggestion {
            title: "t".into(),
            body: "- a".into(),
            base: "main".into(),
            base_remote: Some("origin".into()),
            existing: None,
            compare_url: Some("https://github.com/o/r/compare/main...b?expand=1".into()),
            repo: Some("o/r".into()),
            push_remote: Some("fork".into()),
            push_to: Some("fork/b".into()),
            needs_push: true,
        };
        assert_eq!(
            serde_json::to_value(&suggestion).unwrap(),
            json!({"title": "t", "body": "- a", "base": "main", "baseRemote": "origin", "existing": null,
                   "compareUrl": "https://github.com/o/r/compare/main...b?expand=1",
                   "repo": "o/r", "pushRemote": "fork", "pushTo": "fork/b", "needsPush": true})
        );
        for (reason, name) in [
            (PrUnavailable::NoGh, "no_gh"),
            (PrUnavailable::SignedOut, "signed_out"),
            (PrUnavailable::NotGithub, "not_github"),
            (PrUnavailable::Failed, "failed"),
        ] {
            assert_eq!(serde_json::to_value(reason).unwrap(), name);
        }
        assert_eq!(
            serde_json::to_value(PrState::default()).unwrap(),
            json!({"status": "unknown", "reason": null, "loadedAtMs": null, "partial": false})
        );
    }

    #[test]
    fn worktree_info_and_status_shapes() {
        let wt = WorktreeInfo {
            path: "/r".into(),
            head: None,
            branch: Some("main".into()),
            is_main: true,
            locked: false,
            prunable: true,
            ..Default::default()
        };
        let v = serde_json::to_value(&wt).unwrap();
        assert_eq!(
            v,
            json!({"path": "/r", "head": null, "branch": "main", "isMain": true,
                   "locked": false, "prunable": true, "active": false, "status": null,
                   "upstream": null, "unpushed": null, "inProgress": null,
                   "lockReason": null, "pr": null})
        );
        assert_eq!(serde_json::from_value::<WorktreeInfo>(v).unwrap(), wt);
        let full = WorktreeInfo {
            active: true,
            status: Some(WorktreeStatus::default()),
            // Branch stream/main on remote up, whose short name a remote up/stream would
            // give too: the remote and the branch are sent as configured.
            upstream: Some(WorktreeUpstream {
                name: "up/stream/main".into(),
                remote: Some("up".into()),
                branch: Some("stream/main".into()),
                ahead: 2,
                behind: 1,
            }),
            unpushed: Some(3),
            in_progress: Some(InProgressKind::CherryPick),
            lock_reason: Some("on a usb disk".into()),
            pr: Some(PullRequest {
                number: 7,
                title: "t".into(),
                url: "https://example.invalid/7".into(),
                state: PullRequestState::Draft,
                head: "feature".into(),
                base: "main".into(),
            }),
            ..wt
        };
        let v = serde_json::to_value(&full).unwrap();
        assert_eq!(
            v["upstream"],
            json!({"name": "up/stream/main", "remote": "up", "branch": "stream/main",
                   "ahead": 2, "behind": 1})
        );
        assert_eq!(v["inProgress"], "cherry-pick");
        assert_eq!(v["lockReason"], "on a usb disk");
        assert_eq!(v["pr"]["state"], "draft");
        assert_eq!(serde_json::from_value::<WorktreeInfo>(v).unwrap(), full);

        let st = WorktreeStatus {
            changed: 1,
            untracked: 2,
            conflicted: 3,
            conflicted_paths: vec!["a b.txt".into()],
        };
        let v = serde_json::to_value(&st).unwrap();
        assert_eq!(
            v,
            json!({"changed": 1, "untracked": 2, "conflicted": 3, "conflictedPaths": ["a b.txt"]})
        );
        assert_eq!(serde_json::from_value::<WorktreeStatus>(v).unwrap(), st);
    }

    #[test]
    fn file_status_is_one_letter() {
        let all = [
            (FileStatus::A, "A"),
            (FileStatus::M, "M"),
            (FileStatus::D, "D"),
            (FileStatus::R, "R"),
            (FileStatus::C, "C"),
            (FileStatus::T, "T"),
        ];
        for (status, letter) in all {
            assert_eq!(serde_json::to_value(status).unwrap(), letter);
            assert_eq!(
                serde_json::from_value::<FileStatus>(json!(letter)).unwrap(),
                status
            );
        }
    }

    #[test]
    fn file_diff_shape() {
        let d = FileDiff {
            path: "b.txt".into(),
            old_path: Some("a.txt".into()),
            status: EntryStatus::R,
            old_mode: Some("100644".into()),
            new_mode: Some("100644".into()),
            similarity: Some(90),
            additions: 1,
            deletions: 0,
            conflicted: false,
            body: DiffBody::Text {
                hunks: vec![DiffHunk {
                    old_start: 1,
                    old_lines: 1,
                    new_start: 1,
                    new_lines: 2,
                    header: "fn x()".into(),
                    lines: vec![
                        DiffLine {
                            kind: DiffLineKind::Context,
                            old: Some(1),
                            new: Some(1),
                            text: "a".into(),
                            cr: false,
                        },
                        DiffLine {
                            kind: DiffLineKind::Add,
                            old: None,
                            new: Some(2),
                            text: "b".into(),
                            cr: true,
                        },
                    ],
                }],
                truncated: false,
            },
            syntax: None,
        };
        let v = serde_json::to_value(&d).unwrap();
        assert_eq!(
            v,
            json!({"path": "b.txt", "oldPath": "a.txt", "status": "R", "oldMode": "100644",
                   "newMode": "100644", "similarity": 90, "additions": 1, "deletions": 0,
                   "conflicted": false,
                   "body": {"kind": "text", "truncated": false, "hunks": [
                       {"oldStart": 1, "oldLines": 1, "newStart": 1, "newLines": 2, "header": "fn x()",
                        "lines": [{"kind": "context", "old": 1, "new": 1, "text": "a"},
                                  {"kind": "add", "old": null, "new": 2, "text": "b", "cr": true}]}]}})
        );
        assert_eq!(serde_json::from_value::<FileDiff>(v).unwrap(), d);
        // Its colours' ticket, when they are being worked out.
        let ticketed = FileDiff {
            syntax: Some(7),
            ..d.clone()
        };
        assert_eq!(serde_json::to_value(&ticketed).unwrap()["syntax"], json!(7));
        for (body, json) in [
            (DiffBody::Binary, json!({"kind": "binary"})),
            (
                DiffBody::TooLarge {
                    size: Some(9),
                    can_show: true,
                },
                json!({"kind": "tooLarge", "size": 9, "canShow": true}),
            ),
            (DiffBody::NoText, json!({"kind": "noText"})),
            (
                DiffBody::Submodule {
                    old: None,
                    new: Some("c".into()),
                },
                json!({"kind": "submodule", "old": null, "new": "c"}),
            ),
            (DiffBody::Unchanged, json!({"kind": "unchanged"})),
            (DiffBody::Missing, json!({"kind": "missing"})),
            (DiffBody::NotGiven, json!({"kind": "notGiven"})),
        ] {
            assert_eq!(serde_json::to_value(&body).unwrap(), json);
        }
        assert_eq!(
            serde_json::from_value::<DiffSource>(
                json!({"kind": "worktree", "worktree": "/r", "untracked": true})
            )
            .unwrap(),
            DiffSource::Worktree {
                worktree: "/r".into(),
                untracked: true
            }
        );
        assert_eq!(
            serde_json::from_value::<DiffSource>(
                json!({"kind": "commits", "from": null, "to": "c"})
            )
            .unwrap(),
            DiffSource::Commits {
                from: None,
                to: "c".into()
            }
        );
    }

    #[test]
    fn worktree_files_shape() {
        let files = WorktreeFiles {
            files: vec![FileEntry {
                path: "new name".into(),
                orig_path: Some("old".into()),
                status: EntryStatus::R,
                staged: true,
                unstaged: false,
                committable: false,
                reason: Some("why".into()),
            }],
            truncated: true,
            merge_message: Some("Merge branch 'x'".into()),
            push_remote: Some("fork".into()),
        };
        let v = serde_json::to_value(&files).unwrap();
        assert_eq!(
            v,
            json!({"files": [{"path": "new name", "origPath": "old", "status": "R",
                              "staged": true, "unstaged": false, "committable": false,
                              "reason": "why"}],
                   "truncated": true, "mergeMessage": "Merge branch 'x'", "pushRemote": "fork"})
        );
        assert_eq!(serde_json::from_value::<WorktreeFiles>(v).unwrap(), files);
        let letters = [
            (EntryStatus::M, "M"),
            (EntryStatus::A, "A"),
            (EntryStatus::D, "D"),
            (EntryStatus::R, "R"),
            (EntryStatus::C, "C"),
            (EntryStatus::T, "T"),
            (EntryStatus::U, "U"),
            (EntryStatus::Untracked, "?"),
        ];
        for (status, letter) in letters {
            assert_eq!(serde_json::to_value(status).unwrap(), letter);
        }
    }

    #[test]
    fn commit_details_shape() {
        let d = CommitDetails {
            hash: "h".into(),
            parents: vec!["p".into()],
            author: "A".into(),
            author_email: "a@x".into(),
            author_time: 1,
            committer: "C".into(),
            committer_email: "c@x".into(),
            commit_time: 2,
            message: "m".into(),
            shallow_boundary: false,
            files: vec![FileChange {
                path: "new".into(),
                old_path: Some("old".into()),
                status: FileStatus::R,
                additions: None,
                deletions: Some(0),
            }],
        };
        let v = serde_json::to_value(&d).unwrap();
        assert_eq!(
            v,
            json!({
                "hash": "h", "parents": ["p"], "author": "A", "authorEmail": "a@x",
                "authorTime": 1, "committer": "C", "committerEmail": "c@x", "commitTime": 2,
                "message": "m", "shallowBoundary": false,
                "files": [{"path": "new", "oldPath": "old", "status": "R",
                           "additions": null, "deletions": 0}]
            })
        );
        assert_eq!(serde_json::from_value::<CommitDetails>(v).unwrap(), d);
    }

    #[test]
    fn repo_snapshot_shape() {
        let snap = RepoSnapshot {
            repo_id: 7,
            name: "r".into(),
            root_path: "/r".into(),
            active_worktree: "/w".into(),
            generation: 3,
            total_rows: 10,
            loading: true,
            max_lane: 2,
            head: HeadInfo {
                branch: None,
                hash: Some("h".into()),
            },
            branches: vec!["main".into()],
            remote_branches: vec!["origin/main".into()],
            branch_tips: vec![BranchTip {
                hash: "c".repeat(40),
                time: 1_700_000_000,
                author: "Ada".into(),
                subject: "Fix the parser".into(),
            }],
            remote_branch_tips: vec![BranchTip {
                hash: "d".repeat(40),
                time: 5,
                author: "Grace".into(),
                subject: "Start".into(),
            }],
            remotes: vec!["origin".into()],
            worktrees: vec![],
            status: WorktreeStatus {
                changed: 2,
                untracked: 1,
                ..WorktreeStatus::default()
            },
            uncommitted_subject: "Uncommitted changes (3)".into(),
            view_options: ViewOptions {
                branches: None,
                show_remotes: true,
                show_tags: true,
                show_stashes: true,
            },
            fetch: FetchState::default(),
            op: Some(RunningOp {
                id: 4,
                title: "Create branch x".into(),
                started_at_ms: 9,
                queued: 1,
            }),
            prs: PrState {
                status: PrStatus::Ready,
                reason: Some(PrUnavailable::Failed),
                loaded_at_ms: Some(5),
                partial: true,
            },
            branch_prs: BTreeMap::from([(
                "fix/x".to_owned(),
                PullRequest {
                    number: 12,
                    title: "Fix".into(),
                    url: "https://github.com/o/r/pull/12".into(),
                    state: PullRequestState::Open,
                    head: "fix/x".into(),
                    base: "main".into(),
                },
            )]),
            remote_heads: BTreeMap::from([("origin".to_owned(), "main".to_owned())]),
            in_progress: Some(InProgress {
                kind: InProgressKind::CherryPick,
                files: vec![ConflictFile {
                    path: "a b.txt".into(),
                    state: ConflictState::Resolved,
                }],
                file_count: 1,
                step: None,
                total: None,
                subject: Some("fix".into()),
                incoming: Some("0123abcd".into()),
                rebasing: None,
                commit: None,
                empty: false,
            }),
            seq: 12,
        };
        let v = serde_json::to_value(&snap).unwrap();
        assert_eq!(
            v,
            json!({
                "repoId": 7, "name": "r", "rootPath": "/r", "activeWorktree": "/w",
                "generation": 3, "totalRows": 10, "loading": true, "maxLane": 2,
                "head": {"branch": null, "hash": "h"},
                "branches": ["main"], "remoteBranches": ["origin/main"],
                "branchTips": [{"hash": "c".repeat(40), "time": 1_700_000_000, "author": "Ada",
                                "subject": "Fix the parser"}],
                "remoteBranchTips": [{"hash": "d".repeat(40), "time": 5, "author": "Grace",
                                      "subject": "Start"}],
                "remotes": ["origin"],
                "worktrees": [], "status": {"changed": 2, "untracked": 1, "conflicted": 0,
                           "conflictedPaths": []},
                "uncommittedSubject": "Uncommitted changes (3)",
                "viewOptions": {"branches": null, "showRemotes": true, "showTags": true,
                                "showStashes": true},
                "fetch": {"running": false, "lastError": null, "lastErrorDetail": null, "lastAtMs": null, "fetchedAtMs": null},
                "op": {"id": 4, "title": "Create branch x", "startedAtMs": 9, "queued": 1},
                "prs": {"status": "ready", "reason": "failed", "loadedAtMs": 5, "partial": true},
                "branchPrs": {"fix/x": {"number": 12, "title": "Fix",
                                        "url": "https://github.com/o/r/pull/12", "state": "open",
                                        "head": "fix/x", "base": "main"}},
                "remoteHeads": {"origin": "main"},
                "inProgress": {"kind": "cherry-pick",
                               "files": [{"path": "a b.txt", "state": "resolved"}],
                               "fileCount": 1, "step": null, "total": null, "subject": "fix",
                               "incoming": "0123abcd", "rebasing": null, "commit": null,
                               "empty": false},
                "seq": 12
            })
        );
        assert_eq!(serde_json::from_value::<RepoSnapshot>(v).unwrap(), snap);
    }

    #[test]
    fn rows_page_shape() {
        let page = RowsPage {
            generation: 2,
            start: 5,
            rows: vec![CommitRow {
                index: 5,
                kind: RowKind::Uncommitted,
                hash: "UNCOMMITTED".into(),
                parents: vec!["p".into()],
                author: "A".into(),
                email: "a@x".into(),
                time: 9,
                subject: "s".into(),
                lane: 1,
                color: 4,
                edges: vec![Edge {
                    from: 1,
                    to: 0,
                    color: 4,
                    half: EdgeHalf::Bottom,
                }],
                labels: vec![RefLabel {
                    kind: RefKind::Branch,
                    name: "main".into(),
                    remotes: vec!["origin".into()],
                    current: true,
                    worktree_path: Some("/r".into()),
                    upstream: Some("origin/main".into()),
                    ahead: 1,
                    behind: 2,
                    pr: Some(PullRequest {
                        number: 12,
                        title: "Fix".into(),
                        url: "https://github.com/o/r/pull/12".into(),
                        state: PullRequestState::Draft,
                        head: "main".into(),
                        base: "trunk".into(),
                    }),
                }],
                is_head: false,
                is_merge: true,
                detached_worktrees: vec!["/d".into()],
            }],
        };
        assert_eq!(
            serde_json::to_value(&page).unwrap(),
            json!({
                "generation": 2, "start": 5,
                "rows": [{
                    "index": 5, "kind": "uncommitted", "hash": "UNCOMMITTED", "parents": ["p"],
                    "author": "A", "email": "a@x", "time": 9, "subject": "s",
                    "lane": 1, "color": 4,
                    "edges": [{"from": 1, "to": 0, "color": 4, "half": "bottom"}],
                    "labels": [{"kind": "branch", "name": "main", "remotes": ["origin"],
                                "current": true, "worktreePath": "/r",
                                "upstream": "origin/main", "ahead": 1, "behind": 2,
                                "pr": {"number": 12, "title": "Fix",
                                       "url": "https://github.com/o/r/pull/12", "state": "draft",
                                       "head": "main", "base": "trunk"}}],
                    "isHead": false, "isMerge": true, "detachedWorktrees": ["/d"]
                }]
            })
        );
        assert_eq!(serde_json::to_value(RowKind::Commit).unwrap(), "commit");
        assert_eq!(serde_json::to_value(RefKind::Tag).unwrap(), "tag");
    }
}

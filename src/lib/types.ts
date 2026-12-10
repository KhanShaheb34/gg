// Types that cross the boundary to the core. They mirror crates/gg-core/src/dto.rs (and the
// Boundary Types of the plan) exactly; change both together.

export type CoreErrorDto = {
  code:
    | "not_a_repo"
    | "bare_repo"
    | "path_missing"
    | "git_not_found"
    | "git_failed"
    | "unknown_repo"
    | "stale_generation"
    | "bad_request"
    | "io"
    | "bad_name" // a branch or tag name git would not take, or one that is taken
    | "busy"
    | "nothing_to_do";
  message: string;
  detail: string | null;
  field?: InputField; // the form field it is about, when the core knows (create worktree)
};

/** A field of the form a request came from, which a refusal or error is about. */
export type InputField = "location" | "name" | "owner";

export type ViewOptions = { branches: string[] | null; showRemotes: boolean; showTags: boolean; showStashes: boolean }; // branches null = all
export type WorktreeInfo = {
  path: string;
  head: string | null;
  branch: string | null;
  isMain: boolean;
  locked: boolean;
  prunable: boolean;
  active: boolean; // every action runs in the active worktree
  status: WorktreeStatus | null; // null until read; the active one's is the snapshot's `status`
  // null = no upstream (or detached). `remote` and `branch` as configured ("origin", "main"; remote "." for a local
  // branch): `name` cannot say where the remote's name ends ("up/stream/main" is "stream/main" on "up" or "main" on "up/stream").
  upstream: { name: string; remote: string | null; branch: string | null; ahead: number; behind: number } | null;
  unpushed: number | null; // commits of its HEAD on no remote-tracking branch; null = unknown
  inProgress: InProgress["kind"] | null;
  lockReason: string | null; // when locked with a reason
  pr: PullRequest | null; // its branch's open pull request, once loaded
};
export type PullRequest = { number: number; title: string; url: string; state: "open" | "draft"; head: string; base: string };
/**
 * The repository's open pull requests (loaded through `gh` with a fetch or a refresh the user
 * asks for, at most once a minute). `ready` with reason `failed`: the last reload failed and the
 * list shown is as of `loadedAtMs` (dim it by age). `partial`: 1000 were listed, some markers
 * may be missing.
 */
export type PrState = {
  status: "unknown" | "loading" | "ready" | "unavailable";
  reason: PrUnavailable | null;
  loadedAtMs: number | null;
  partial: boolean;
};
export type PrUnavailable = "no_gh" | "signed_out" | "not_github" | "failed";
/** What `pr_suggest` offers for a new pull request; `existing` asked of gh for that branch. */
export type PrSuggestion = {
  title: string;
  body: string;
  base: string;
  baseRemote: string | null; // the remote `base` is on: the repository the pull request goes to (null: no remote)
  existing: PullRequest | null;
  compareUrl: string | null;
  /** The base repository, "owner/name" (null: its remote names none). */
  repo: string | null;
  /** Where `pr_create` pushes the branch ("fork", "fork/x") and whether it must first: worked out as it will (null: not clear). */
  pushRemote: string | null;
  pushTo: string | null;
  needsPush: boolean;
};
/**
 * One pull request of the Pull requests page (`pr_inbox`). Each is in one group: the user's
 * own, review requested, or mentioned or assigned (`involved`). `key`: `host/owner/name#number`,
 * lowercase. `activity`: since it was last opened in gg (`new`: never opened since it first
 * showed).
 */
export type InboxPr = {
  key: string;
  group: InboxGroup;
  host: string;
  owner: string;
  name: string;
  number: number;
  title: string;
  url: string;
  draft: boolean;
  head: string;
  base: string;
  headRepo: string | null;
  cross: boolean;
  author: string | null;
  updatedAtMs: number | null;
  checks: InboxChecks;
  review: ReviewDecision;
  mentioned: boolean;
  assigned: boolean;
  activity: "none" | "new" | "updated";
  /** As its details last said (a pinned one may be merged or closed). */
  state: "open" | "merged" | "closed";
  /** It conflicts with its base (as its details last said). */
  conflict: boolean;
  /** Its comments, counted as GitHub's own list counts them (conversation and review comments); null: not known yet. */
  comments: number | null;
  /** Its checks, review decision and activity have been read (until then they read as none). */
  details: boolean;
  pinned: boolean;
  /** In one of the lists now (false: a pinned one no list has any more). */
  listed: boolean;
};
export type InboxGroupBy = "role" | "repository" | "status";
export type InboxGroup = "mine" | "review" | "involved";
export type InboxChecks = "none" | "passing" | "failing" | "running";
export type InboxProblem = "no_gh" | "signed_out" | "rate_limited" | "offline" | "failed";
/** How one GitHub host stands on the page: its account, and why its last load failed (its pull requests then as of `loadedAtMs`). */
export type InboxHost = {
  host: string;
  login: string | null;
  problem: InboxProblem | null;
  message: string | null;
  detail: string | null;
  partial: boolean;
  loadedAtMs: number | null;
};
/** The Pull requests page; `fresh`: gh was asked for it (else what gg kept). */
/** `version` grows with each change in the core: an answer with a lower one is older than one shown. */
export type PrInbox = { prs: InboxPr[]; hosts: InboxHost[]; fresh: boolean; pins: string[]; groupBy: InboxGroupBy; version: number };
/** The files a pull request changes (GitHub lists 3000 at most: `truncated`). */
export type PrFiles = { files: PrFile[]; truncated: boolean };
/** An open repository that has a pull request's repository as a remote; `headRemote`: the remote its head branch is on, if any. */
export type InboxRepoMatch = { repoId: number; headRemote: string | null };
/** What a write from the Pull requests page did. */
export type InboxWritten = { done: boolean; message: string; detail: string | null };
/** How a clone ended; on failure `notice` says it as a headline and the line under it. */
export type Cloned = {
  status: "done" | "failed" | "stopped";
  path: string | null;
  message: string;
  notice: Notice | null;
  detail: string | null;
};
/** What a link names (`clone_link`): the repository as owner/name on a host when it names one, and the folder git would make. */
export type LinkInfo = { host: string | null; owner: string | null; name: string | null; folder: string; shorthand: boolean };
/** A link read (`clone_link`): what it names, or why it is refused. */
export type ClonedLink = { link: LinkInfo | null; problem: string | null };
/** Where a clone would go (`clone_dest`), and why not; `makesParent`: the folder above is made by the clone. */
export type DestCheck = { path: string; problem: string | null; makesParent: boolean };
/** One of the user's repositories (`clone_repos`). */
export type ListedRepo = {
  host: string;
  owner: string;
  name: string;
  private: boolean;
  archived: boolean;
  fork: boolean;
  description: string | null;
  pushedAtMs: number | null;
};
/** The user's repositories on a host, the most recently pushed to first (100 at most), or why not. */
export type RepoList = {
  host: string;
  login: string | null;
  repos: ListedRepo[];
  total: number;
  problem: InboxProblem | null;
  message: string | null;
  detail: string | null;
};
/**
 * The accounts of one GitHub host a new repository can be made under (`repo_create_owners`): the
 * signed-in `login` and the organisations it can create repositories in; or why they could not be read.
 */
export type HostOwners = {
  host: string;
  login: string | null;
  orgs: string[];
  problem: InboxProblem | null;
  message: string | null;
  detail: string | null;
};
/** A repository gg already has (`clone_known`), by one of its remotes; `repoId` when it is open. */
export type KnownRepo = { path: string; repoId: number | null; host: string; owner: string; name: string };
/** `clone-progress` event: the latest progress line of a clone. */
export type CloneProgress = { cloneId: string; line: string };

/**
 * What `pr_details` gives of one pull request, as gh knows it now (read when the Pull request
 * tab shows it; at most once every 10 s per pull request in the core). Comments are oldest
 * first, the newest 200; bodies are untrusted Markdown with HTML in it.
 */
export type PrDetails = {
  number: number;
  url: string;
  /** Its description as written: untrusted Markdown, drawn as the comments are. */
  body: string;
  /** Who opened it, when gh says. */
  author: string | null;
  authorIsBot: boolean;
  /** When it was opened. */
  createdAtMs: number | null;
  state: "open" | "merged" | "closed" | "unknown";
  merge: MergeStatus;
  review: ReviewDecision;
  checks: PrCheck[];
  checksSummary: ChecksSummary;
  comments: PrComment[];
  commentsOmitted: number;
  /** Why the review threads could not be read (the rest is shown). */
  threadsError: string | null;
  /** More review threads than were read (the first 50). */
  threadsPartial: boolean;
  /** A comment can be added to the conversation (not archived; locked, only with write access). */
  canComment: boolean;
  loadedAtMs: number;
};
export type MergeStatus = "draft" | "conflicts" | "behind" | "blocked" | "unstable" | "ready" | "unknown";
export type ReviewDecision = "none" | "approved" | "changes_requested" | "review_required";
export type CheckState = "pending" | "passing" | "failing" | "skipped" | "cancelled" | "neutral" | "unknown";
export type PrCheck = {
  name: string;
  workflow: string | null;
  state: CheckState;
  startedAtMs: number | null;
  completedAtMs: number | null;
  /** Its page (https only), if any. */
  url: string | null;
};
export type ChecksSummary = Record<CheckState, number> & { total: number };
export type PrReply = { id: string; author: string; isBot: boolean; createdAtMs: number | null; body: string; url: string };
/**
 * A review thread: where it is, how it stands, its replies, its GraphQL node id (what pr_reply and
 * pr_resolve name; "" when GitHub did not give it) and what the user may do to it, as GitHub says
 * (viewerCanReply, viewerCanResolve, viewerCanUnresolve; false when it did not say).
 */
export type PrThread = {
  id: string;
  path: string;
  line: number | null;
  resolved: boolean;
  outdated: boolean;
  replies: PrReply[];
  canReply: boolean;
  canResolve: boolean;
  canUnresolve: boolean;
};
export type PrComment = PrReply & {
  kind: "comment" | "review" | "thread";
  reviewState: "approved" | "changes_requested" | "commented" | "dismissed" | "pending" | "unknown" | null;
  thread: PrThread | null;
  /** Hidden on GitHub by a maintainer. */
  minimized: boolean;
};
/** `conflictedPaths`: the conflicted paths, sorted, the first 200 of them. */
export type WorktreeStatus = { changed: number; untracked: number; conflicted: number; conflictedPaths: string[] };
/** `lastError`: why the last fetch failed, in one line; `lastErrorDetail`: git's whole stderr of it. */
export type FetchState = {
  running: boolean;
  lastError: string | null;
  lastErrorDetail: string | null;
  lastAtMs: number | null;
  /** When the repository was last fetched, by gg or anything else (its newest non-empty FETCH_HEAD), epoch ms; null while nothing says. */
  fetchedAtMs: number | null;
};

export type RepoSnapshot = {
  repoId: number;
  name: string;
  rootPath: string;
  activeWorktree: string;
  generation: number;
  totalRows: number;
  loading: boolean;
  maxLane: number;
  head: { branch: string | null; hash: string | null };
  branches: string[];
  remoteBranches: string[];
  /** The commit each of `branches` points at: `branchTips[i]` is that of `branches[i]`. */
  branchTips: BranchTip[];
  /** The commit each of `remoteBranches` points at, in the same order. */
  remoteBranchTips: BranchTip[];
  remotes: string[];
  worktrees: WorktreeInfo[];
  status: WorktreeStatus;
  /** The uncommitted row's subject for `status` ("Uncommitted changes (3)"); rows read before a count changed keep the old one. */
  uncommittedSubject: string;
  viewOptions: ViewOptions;
  fetch: FetchState;
  /** The operation running on this repository; `queued`: requests waiting behind it. */
  op: { id: number; title: string; startedAtMs: number; queued: number } | null;
  prs: PrState;
  /** The open pull request of each local branch that has one, from the list last loaded (whatever the graph shows). */
  branchPrs: Record<string, PullRequest>;
  /** Each remote's default branch, as its HEAD names it ("origin" → "main"); none for a remote without one. */
  remoteHeads: Record<string, string>;
  inProgress: InProgress | null;
  /** Grows by one per repository with each snapshot that changes anything and each operation outcome; drop older ones. */
  seq: number;
};

/** The commit a branch points at, read with the branches (one `for-each-ref`). `time`: committer time, unix seconds (0: unknown). */
export type BranchTip = { hash: string; time: number; author: string; subject: string };

/**
 * What `open_repo` answers: the repository's snapshot. A folder in a linked worktree makes
 * that worktree active; `openedWorktree` is that worktree when it could not be made active
 * (an operation runs or waits in the repository): the tab goes on in `activeWorktree`.
 */
export type OpenedRepo = RepoSnapshot & { openedWorktree: string | null };

/** A merge, rebase, cherry-pick or revert git stopped in. */
export type InProgress = {
  kind: "merge" | "rebase" | "cherry-pick" | "revert";
  files: ConflictFile[]; // the conflicted files, relative to the worktree, sorted: the first 200
  fileCount: number; // how many are conflicted in all
  step: number | null; // rebase only
  total: number | null; // rebase only
  subject: string | null; // what is being applied: the incoming branch or the commit's subject
  // what comes in: merge, the branch or ref merged; rebase, what it goes onto; cherry-pick/revert, the 8-char hash
  incoming: string | null;
  rebasing: string | null; // rebase only: the branch being rebased
  // rebase, cherry-pick or revert: the commit git stopped on, in full (what a skip is for)
  commit: string | null;
  // that commit has no changes left (nothing conflicted, everything as HEAD has it): continuing
  // would be refused as empty; skip it, or abort
  empty: boolean;
};

/**
 * A conflicted file. `markers`: it still has a conflict-marker line; `undecided`: git kept one
 * side (binary, deleted or added on one side) or it cannot be judged; `resolved`: no marker left.
 */
export type ConflictFile = { path: string; state: "markers" | "undecided" | "resolved" };

export type Edge = { from: number; to: number; color: number; half: "top" | "bottom" | "full" };
export type RefLabel = {
  kind: "branch" | "remote" | "tag" | "stash"; // stash: name "stash@{0}"
  name: string;
  remotes: string[]; // branch only: remotes whose same-named branch is at this commit
  current: boolean; // checked out in the active worktree
  worktreePath: string | null; // checked out in this (any) worktree
  upstream: string | null;
  ahead: number;
  behind: number;
  pr: PullRequest | null; // branch and remote branch: its open pull request (in full: the marker shows and opens it)
};
export type CommitRow = {
  index: number;
  kind: "commit" | "uncommitted" | "stash";
  hash: string;
  parents: string[];
  author: string;
  email: string;
  time: number; // author time, unix seconds
  subject: string;
  lane: number;
  color: number;
  edges: Edge[];
  labels: RefLabel[];
  isHead: boolean;
  isMerge: boolean;
  detachedWorktrees: string[]; // worktree paths with detached HEAD at this commit
};
export type RowsPage = { generation: number; start: number; rows: CommitRow[] };

export type FileChange = {
  path: string;
  oldPath: string | null;
  status: "A" | "M" | "D" | "R" | "C" | "T";
  additions: number | null;
  deletions: number | null;
};
/**
 * What `branch_files` gives: the files a worktree's branch changes in its own commits, from
 * where it left `base` (merge-base(base, HEAD)..HEAD; renames one row, binary files without
 * counts), in path order, the first 500 (`total`: how many in all). Null from the core when
 * there is no such list (detached, the default branch itself, no base known, nothing changed).
 */
export type BranchFiles = {
  branch: string;
  /** "origin/main", or a local branch when a pull request's base is only that. */
  base: string;
  baseCommit: string;
  mergeBase: string;
  head: string;
  files: FileChange[];
  total: number;
};
/** Rows of `generation` whose commit message (subject and body) matches a search. */
export type BodyHits = { generation: number; rows: number[] };

export type CommitDetails = {
  hash: string;
  parents: string[];
  author: string;
  authorEmail: string;
  authorTime: number;
  committer: string;
  committerEmail: string;
  commitTime: number;
  message: string;
  files: FileChange[];
  /** No parents because a shallow clone's history is cut here (it is no root commit). */
  shallowBoundary: boolean;
};

/**
 * Defaults: system, 300 (0 = off), null (the system's default opener), null (the platform's terminal), "../{repo}.worktrees/{branch}", …, true, true.
 * `worktreePattern`: where new worktrees go, relative to the main worktree; {repo} {branch} filled in, must contain {branch}
 * and lead outside the main worktree (a suggestion that would land inside a worktree or the git dir uses the default).
 */
export type Settings = {
  theme: "system" | "light" | "dark";
  fetchIntervalSecs: number;
  editorCommand: string | null;
  /** Opens a terminal in a folder: `{path}` stands for it, else it is added last; null = the platform's terminal. */
  terminalCommand: string | null;
  /** Where new worktrees go by default, relative to the main worktree: {repo}, {branch}. */
  worktreePattern: string;
  /** How dates are shown (see format.ts `DateFormat`). */
  dateFormat: "standard" | "relative" | "iso" | "locale";
  /** gg looks for a new version of itself shortly after it starts and about once a day. */
  checkForUpdates: boolean;
  /** Each update check also sends one small request to gg.shakirul.com, which counts it anonymously (off: none). */
  countUsage: boolean;
  /** A push the user asks for shows the side panel's Pull request tab when the branch has no pull request. */
  openPrTabAfterPush: boolean;
  /** The command-line AI tool "Generate with AI" runs: the first installed, or the one named. */
  aiTool: "auto" | AiTool;
  /** Each tool's model ("" runs the tool's own default); a tool not listed takes gg's default for it. */
  aiModels: Record<string, string>;
  /** The commit message prompt template; null is gg's default. */
  aiCommitPrompt: string | null;
  /** The pull request prompt template; null is gg's default. */
  aiPrPrompt: string | null;
  /** The tools whose first-use notice the user went on from. */
  aiNoticeSeen: AiTool[];
  /** The folder clones go into by default (a full path); null is the platform's (AppState's cloneDirDefault). */
  cloneDir: string | null;
  /** The diff view wraps long lines (off: they scroll sideways). */
  diffWrap: boolean;
  /** The diff view colours code by its syntax (off: no colouring work at all). */
  diffSyntax: boolean;
};

/** A command-line AI tool gg can run (the core's `AiTool`). */
export type AiTool = "claude" | "codex";

/** One AI tool as gg finds it on this computer. */
export type AiToolInfo = {
  tool: AiTool;
  /** "Claude Code". */
  name: string;
  /** Who it sends prompts to: "Anthropic". */
  provider: string;
  installed: boolean;
  /** Its version, once the settings asked. */
  version: string | null;
  path: string | null;
  installUrl: string;
  /** What to run in a terminal to sign in ("claude", "codex login"). */
  signIn: string;
  /** gg's default model for it ("" for the tool's own). */
  defaultModel: string;
  /** Models offered; any other can be typed. */
  models: string[];
};

/** What `ai_tools` returns: each tool, and the one that runs with the settings as they are. */
export type AiTools = {
  tools: AiToolInfo[];
  chosen: AiTool | null;
  /** gg's default prompt templates, and the variables each takes. */
  commitPrompt: string;
  commitVariables: string[];
  prPrompt: string;
  prVariables: string[];
};

/** What "Generate with AI" is asked to write. */
export type AiTask =
  | { kind: "commit"; path: string; paths: string[] }
  | { kind: "pr"; branch: string; base: string; baseRemote: string | null; title: string; body: string; draft: boolean };

export type AiFailureKind =
  | "no_tool"
  | "signed_out"
  | "limited"
  | "timed_out"
  | "cancelled"
  | "empty"
  | "nothing"
  | "bad_model"
  | "failed";

/** What `ai_generate` returns. */
export type AiOutcome =
  | {
      status: "done";
      tool: AiTool;
      model: string;
      message: string | null;
      title: string | null;
      body: string | null;
      draft: boolean | null;
      logFrom: number;
    }
  | { status: "failed"; tool: AiTool | null; kind: AiFailureKind; message: string; detail: string; logFrom: number };

/**
 * Where gg updating itself stands (the core's `UpdateStatus`, sent as `update-changed`):
 * `unavailable` in a build that does not update itself; `available`: a newer version this
 * copy cannot install itself (`reason` says why); `failed` says which step and why.
 */
export type UpdateStatus =
  | { state: "unavailable" }
  | { state: "idle" }
  | { state: "checking" }
  | { state: "upToDate"; checkedAtMs: number }
  | { state: "downloading"; version: string; received: number; total: number | null }
  | { state: "ready"; version: string }
  | { state: "installing"; version: string }
  | { state: "available"; version: string; reason: string }
  | {
      state: "failed";
      step: "check" | "download" | "install";
      version: string | null;
      message: string;
      detail: string | null;
      atMs: number;
    };
/** What `open_external` opens: a worktree (`path`; the active one when omitted) or an `https://` page. */
/** `url`: a page of the repository's GitHub host; `link`: a link of a comment or check (any https address). */
export type ExternalRequest = { target: "editor" | "terminal" | "reveal"; path?: string } | { target: "url" | "link"; url: string };
/**
 * Kept per repository. Defaults: mergeNoFf true, sidePanel true. `activeWorktree`: the worktree
 * remembered as active (null = the main one); set by the core. `sidePanel`: the side panel
 * shows while the window is wide enough to dock it.
 */
/** `prBases`: the base each branch's last pull request went into, offered for its next one. */
export type RepoPrefs = { mergeNoFf: boolean; activeWorktree: string | null; sidePanel: boolean; prBases: Record<string, string> };
export type Recent = { path: string; name: string; lastOpenedMs: number };
export type AppState = {
  recents: Recent[];
  session: { tabs: string[]; active: string | null };
  settings: Settings;
  launchPath: string | null;
  homeDir: string | null; // the user's home folder, for showing paths as ~/…
  cloneDirDefault: string | null; // where clones go when the settings name no folder (~/Developer on macOS, ~/Projects elsewhere)
  settingsProblem: string | null; // why settings are not being saved (unreadable file); null when they are
  settingsFile: string; // the file settings are kept in (it may not exist until something is saved)
  gitProblem: string | null; // the git found is too old (before 2.36), said once; null when it is not
  cli: CliState; // the `gg` terminal command
  version: string; // gg's own ("0.1.0")
};

/** Who made the link that is the `gg` command: a Homebrew cask (into the app bundle), or someone the app cannot tell. */
export type CliLink = "homebrew" | "other";

/** The `gg` terminal command (`install_cli`, `uninstall_cli`). */
export type CliState = {
  installed: string | null; // the gg command that is gg's, first on the login PATH (a launcher the app wrote, or a link to one); null when none
  link: CliLink | null; // `installed` is a link to gg's launcher made outside the app, which it never replaces or removes; null when the app wrote it (or none)
  shadowedBy: string | null; // what the login shell runs for `gg` instead ("an alias for …"); null when nothing or not known
  candidates: string[]; // folders it can be written to, best first (on PATH, writable, not in a repository)
  shadowConflict: ShellConflict | null; // what `shadowedBy` is when a line of gg's can turn it off (an alias or a function); null otherwise
  turnOff: TurnOff | null; // gg can turn off the shell's gg (an alias or function of zsh or bash) with one line, if asked; null otherwise
  shellLine: string | null; // the shell start-up file holding the line gg added to turn off the shell's gg; null when none
};

/** The shell's own `gg` that a line gg adds would turn off: an alias or a shell function. */
export type ShellConflict = "alias" | "function";

/** What a line gg may add would turn off, and the start-up file it would go at the end of. */
export type TurnOff = { conflict: ShellConflict; file: string };

/** What asking gg to turn off the shell's `gg` did (`install_cli` with `turnOff`, `turn_off_shell_gg`). */
export type ShellLineAdded = {
  file: string; // the start-up file the line went in, or was to go in
  conflict: ShellConflict;
  added: boolean; // added now; false when it was there already, or `problem` stopped it
  problem: string | null; // why it could not be added (nothing was written), one or two sentences; null when the line is in the file
  checked: boolean; // the shell answered when asked again: `shadowedBy` says whether the line worked
};

/** What taking gg's line out of the shell's start-up files did (`remove_shell_line`, `uninstall_cli`). */
export type ShellLineRemoved = {
  lineRemovedFrom: string[]; // the files a line of gg's was taken out of (none when there was none)
  lineProblem: string | null; // why a line could not be taken out, or one changed since was left alone; null when nothing stands in the way
};

/**
 * One git command the core ran (`command_log`); `args` excludes the injected `-c` options. The
 * userinfo of URLs in `args`, `stdout` and `stderr` is masked by the core ("https://***@host/…"),
 * as in every message, outcome, event and error it hands the UI.
 */
export type CommandRecord = {
  id: number;
  program: string; // "git", or another tool the core ran ("gh")
  kind: "read" | "write";
  cwd: string;
  args: string[];
  startedAtMs: number;
  durationMs: number;
  exitCode: number;
  stdout: string;
  stderr: string;
  repoId: number | null; // the repository it ran for
  opId: number | null; // the operation it was part of
  opTitle: string | null; // that operation's title, once it has one
};

export type MergeTarget = { kind: "branch" | "remote" | "commit"; name: string }; // name: branch, "origin/x" or full hash

/** What HEAD points at: the branch (null when detached) and the commit (null before the first). */
export type HeadInfo = RepoSnapshot["head"];

/**
 * One operation for `run_op`. A request on the branch checked out carries `expectHead`: HEAD as
 * the UI showed it when the user asked; the core refuses it, running nothing, if another
 * branch is checked out by its turn (reset, continue, abort and skip: also if the commit moved).
 * Every request that runs in a working directory (all but push, push_tag, delete_tag,
 * delete_remote_branch and fetch_into_local) carries `expectWorktree`: the `activeWorktree` of
 * the snapshot it was asked from; the core refuses it if another worktree is active by its turn.
 */
export type OpRequest =
  | { op: "checkout_branch"; branch: string; fastForward: boolean; expectWorktree: string }
  | { op: "checkout_remote"; remoteBranch: string; localName: string; expectWorktree: string }
  | { op: "checkout_commit"; hash: string; expectWorktree: string }
  | { op: "create_branch"; name: string; at: string; checkout: boolean; expectWorktree: string }
  | { op: "rename_branch"; branch: string; newName: string; expectWorktree: string }
  | { op: "delete_branch"; branch: string; expectWorktree: string }
  | { op: "merge"; target: MergeTarget; noFf: boolean; squash: boolean; noCommit: boolean; expectHead: HeadInfo; expectWorktree: string }
  | { op: "rebase"; onto: string; expectHead: HeadInfo; expectWorktree: string } // onto: local or remote branch name
  | { op: "cherry_pick"; hash: string; mainline: number | null; noCommit: boolean; expectHead: HeadInfo; expectWorktree: string }
  | { op: "revert"; hash: string; mainline: number | null; expectHead: HeadInfo; expectWorktree: string }
  | { op: "reset"; hash: string; mode: "soft" | "mixed" | "hard"; expectHead: HeadInfo; expectWorktree: string }
  | { op: "create_tag"; name: string; hash: string; message: string | null; expectWorktree: string }
  | { op: "delete_tag"; name: string; remote: string | null } // remote set = also delete there
  | { op: "push_tag"; name: string; remote: string }
  // to: null = the branch of the same name on the remote; else the branch's upstream there,
  // picked in the Push dialog. An existing upstream is never changed; one is set if there is none.
  // force: with lease, the force_push danger's token once confirmed
  | { op: "push"; branch: string; remote: string; to: string | null; force: boolean }
  | { op: "pull"; branch: string; mode: "default" | "merge" | "rebase"; expectHead: HeadInfo; expectWorktree: string }
  | { op: "fetch_into_local"; remoteBranch: string; localName: string }
  | { op: "delete_remote_branch"; remote: string; branch: string }
  // paths: empty = every change; else only those files' changes (as worktree_files lists them), a new file among them too
  | { op: "stash_save"; message: string | null; includeUntracked: boolean; paths: string[]; expectWorktree: string }
  | { op: "stash_apply" | "stash_pop"; stash: string; expectHead: HeadInfo; expectWorktree: string } // stash commit hash
  | { op: "stash_drop"; stash: string; expectWorktree: string }
  | { op: "stash_branch"; stash: string; name: string; expectWorktree: string }
  | { op: "continue"; evenWithMarkers: boolean; expectHead: HeadInfo; expectWorktree: string } // R31: true = go ahead though files still have conflict markers
  | { op: "abort"; expectHead: HeadInfo; expectWorktree: string } // always the abort danger first
  // leaves out the commit a rebase, cherry-pick or revert stopped on (not a merge): `commit`, else
  // refused; a rebase's skip with other uncommitted changes asks first (skip_discards)
  | { op: "skip"; expectHead: HeadInfo; commit: string; expectWorktree: string }
  // The worktree operations run from the main worktree and name their target (no expectWorktree).
  // path: absolute or relative to the main worktree; a new or empty folder; the new worktree is not made active
  | { op: "worktree_add"; path: string; branch: WorktreeBranch }
  // path: a linked worktree git lists (re-checked in its turn); its work is confirmed first; the active one: main becomes active first
  | {
      op: "worktree_remove";
      path: string;
      deleteBranch: boolean;
      /** The branch and commit the dialog showed: the core deletes nothing if the worktree there is on others now. */
      expectHead: HeadInfo;
    }
  | { op: "worktree_prune" }
  // Commits exactly `paths` (as worktree_files lists them; either side of a rename stands for both) as they
  // are in the working tree in its turn, in a fresh temporary index: other changes, staged or not, stay as
  // they are. push: then pushes the branch to the same-named branch on its remote. While a merge with
  // no conflicts left is in progress, it concludes the merge, and `paths` must be every changed file.
  // empty: no paths, and a commit that changes nothing (git commit --allow-empty); refused while a merge
  // is in progress. Empty paths without it: nothing_to_do; blank message: bad_request.
  // amend: the commit takes the place of the last one (its changes and `paths`' together, with `message`;
  // no paths: the message alone changes); never with push or empty; asks first (rewrite_pushed) when a remote has it.
  | {
      op: "commit";
      paths: string[];
      message: string;
      push: boolean;
      empty: boolean;
      amend: boolean;
      expectHead: HeadInfo;
      expectWorktree: string;
    }
  // History edits of the branch checked out: the commit and those after it are made again (same changes,
  // authors, dates) and the branch moved; files and the staging area are not touched. Refused when a merge
  // comes after the commit; ask first (rewrite_pushed) when a remote has it.
  | { op: "edit_message"; hash: string; message: string; expectHead: HeadInfo; expectWorktree: string }
  // hash and the commit before it become one, with message
  | { op: "squash_commit"; hash: string; message: string; expectHead: HeadInfo; expectWorktree: string }
  // swaps hash with the commit after it (up) or before it; refused when the two change the same lines
  | { op: "move_commit"; hash: string; up: boolean; expectHead: HeadInfo; expectWorktree: string }
  // puts the files back as HEAD has them (a new file is removed), once discard_changes is confirmed
  | { op: "discard"; paths: string[]; expectWorktree: string }
  // takes back what an operation did, as its outcome's undo hint describes it
  | { op: "undo"; undo: Undo; expectWorktree: string }
  // base: a branch on baseRemote, the repository it goes to (null: the one pr_suggest names); every gh command names it
  | { op: "remove_index_lock"; expectWorktree: string } // the active worktree's stale index.lock, once confirmed
  | {
      op: "pr_create";
      branch: string;
      base: string;
      baseRemote: string | null;
      title: string;
      body: string;
      draft: boolean;
      /** The Pull request tab promised GitHub's compare page (no form): the core only pushes, and never runs gh. */
      comparePage: boolean;
    }
  // The Pull request tab's writes, through gh on the repository pr_details reads; the text on gh's stdin.
  // A blank body, pull request 0 or a thread id GitHub would not give: bad_request.
  | { op: "pr_reply"; number: number; threadId: string; body: string }
  | { op: "pr_resolve"; number: number; threadId: string; resolved: boolean }
  | { op: "pr_comment"; number: number; body: string }
  // Makes owner/name on GitHub host `host` through `gh repo create … --source=. --remote origin` (the repository
  // has no `origin`), then pushes `push` (the branch the user saw checked out) with its upstream set, unless it has
  // no commit yet. A name GitHub would not take: bad_name (field "name"); an owner that is not one: field "owner".
  | { op: "repo_create"; host: string; owner: string; name: string; private: boolean; description: string; push: string | null };

/** What a new worktree checks out: an existing local branch, a new branch at a commit (full hash), or a commit, detached. */
export type WorktreeBranch = { existing: string } | { create: string; at: string } | { detach: string };
/**
 * One changed file of a worktree (`worktree_files`): `status` is how the working tree differs from HEAD
 * ("?" untracked, "U" conflicted; "D" also for a file added to the index and deleted since); `origPath`
 * the other side of a rename or copy; `staged`: the index differs from HEAD; `unstaged`: the working
 * tree differs from the index. `committable` false (with `reason`): it cannot be ticked, its name not
 * being valid UTF-8; the core refuses a commit that ticks it.
 */
export type FileEntry = {
  path: string;
  origPath: string | null;
  status: "M" | "A" | "D" | "R" | "C" | "T" | "U" | "?";
  staged: boolean;
  unstaged: boolean;
  committable: boolean;
  reason: string | null;
};
/** `worktree_files`: the changed files sorted by path, the first 5000; `truncated` when there are more. */
export type WorktreeFiles = {
  files: FileEntry[];
  truncated: boolean;
  mergeMessage: string | null; // while a merge is stopped there: git's message for it, comment lines removed
  /** Where Commit & Push sends the branch: git's push remote for it, as Create pull request pushes it (null: detached, or not clear). */
  pushRemote: string | null;
};
/** `worktree_default_path`: the first free folder the pattern gives; `exists`: it is there, empty. */
export type WorktreePath = { path: string; exists: boolean };

export type DangerKind =
  | "force_push"
  | "hard_reset"
  | "delete_unmerged_branch"
  | "delete_remote_branch"
  | "drop_stash"
  | "abort"
  | "skip_discards"
  | "remove_worktree_with_work" // red: changed or untracked files go (--force), or a detached HEAD's commits
  | "remove_worktree_ignored_files" // an ordinary confirmation, not red: only ignored files, which git deletes
  | "delete_unmerged_branch_with_worktree" // red: the branch deleted after its worktree
  | "prune_worktrees" // an ordinary confirmation: the stale entries prune forgets
  | "prune_worktrees_loses_commits" // red: a stale detached entry's commits on no branch, tag or remote go
  | "remove_index_lock" // red: a stale index.lock; another git or an editor may still be using the repository
  | "rewrite_pushed" // red: a commit a remote has already is changed (amend, edit message, squash, move)
  | "discard_changes"; // red: files' uncommitted changes are discarded
/**
 * token: the state the message was worked out from; confirming sends it back with the
 * kind (`Confirmed`), and the core asks again if the state has changed since.
 */
export type Danger = { kind: DangerKind; message: string; detail: string | null; token: string | null };
/** A danger the user confirmed, as `run_op`'s `confirmed` lists it. */
export type Confirmed = { kind: DangerKind; token: string | null };
export type OpHint =
  | { kind: "push"; branch: string; remote: string } // to the branch of the same name there
  | { kind: "fetch" }
  | { kind: "pull"; branch: string }
  | { kind: "force_push"; branch: string; remote: string; to: string | null } // where the rejected push went
  | { kind: "choose_pull_mode"; branch: string }
  | { kind: "skip"; commit: string } // continuing came out empty: skip that commit
  | { kind: "make_active"; worktree: string } // the branch needed is checked out in that worktree
  | { kind: "open_url"; url: string; label: string } // an https page: the pull request, or the compare page
  | { kind: "remove_index_lock"; path: string; worktree: string } // a stale staging-area lock of that worktree
  | { kind: "undo"; undo: Undo }; // take back what the operation did

/**
 * What taking an operation back does (`undo`); refused when the repository is no longer as the
 * operation left it. `head`: the branch checked out goes back from `after` to `before` (soft:
 * files and staging area stay; mixed: the staging area follows; keep: the files follow,
 * uncommitted changes kept). `branch`: a deleted branch is made again. `stash`: a dropped stash
 * goes back in the list. `discard`: discarded changes, kept in commit `kept`, are put back.
 */
export type Undo =
  | { what: "head"; before: string; after: string; how: "soft" | "mixed" | "keep"; branch: string | null }
  | { what: "branch"; name: string; hash: string; upstream: string | null }
  | { what: "stash"; hash: string; message: string }
  | { what: "discard"; kept: string };

/** How `run_op` went. `stopped`: git stopped on conflicts (not a failure); `needs_confirmation`: nothing ran. */
/**
 * A piece of a notice's line: text, a name set off (a branch, a remote branch, a tag, a commit,
 * a stash), or a path (shown from the home folder).
 */
export type Part = { text: string } | { ref: string } | { path: string };
/** What an outcome's notice says: a short headline, and a quieter line under it (empty: none). */
export type Notice = { title: Part[]; note: Part[] };

export type OpOutcome = {
  opId: number;
  status: "done" | "stopped" | "failed" | "needs_confirmation";
  title: string; // "Merge feature/x into staging"
  message: string; // the notice as one plain sentence, for a dialog or panel that shows it in place
  notice: Notice; // the notice: a headline and the line under it, names set off
  detail: string | null; // git's own output on failure
  logFrom: number; // command-log ids of the operation's writes (0, 0 if none ran)
  logTo: number;
  dangers: Danger[]; // non-empty only for needs_confirmation
  hints: OpHint[];
  created: string | null; // worktree_add: the worktree it made, as the snapshot lists it
  committed: string | null; // commit: the commit it made (full hash), whatever came after it
  field: InputField | null; // a refusal about one field of the form it came from (worktree_add)
  snapshot: RepoSnapshot; // after the operation and its refresh; after pull / fetch_into_local maybe before the log reload (a repo-changed with a higher seq follows)
};

/** `op-progress` event: the latest progress line of a network operation (at most 10 a second). */
export type OpProgress = { repoId: number; opId: number; line: string };
/** A pull request's file (`inbox_pr_files`): `patch`, the lines GitHub gave for it (null: it left them out, as for a large or binary file). */
export type PrFile = FileChange & { patch?: string | null };

/** Where a file is looked at for its history and blame: in a worktree (as on the disk), or as a commit has it. */
export type FileAt = { kind: "worktree"; worktree: string } | { kind: "commit"; commit: string };
/** One commit that changed a file (`file_history`): `path` is the file's name there, `oldPath` its name before when this commit renamed or copied it. */
export type FileCommit = {
  hash: string;
  parents: string[];
  author: string;
  /** Author time, unix seconds. */
  time: number;
  subject: string;
  path: string;
  oldPath: string | null;
  status: FileChange["status"];
};
/** The commits that changed a file, newest first; `truncated`: there are more than are listed. */
export type FileHistory = { commits: FileCommit[]; truncated: boolean };
/** A commit a blame's lines are from; `uncommitted`: the lines are not committed yet. */
export type BlameCommit = { hash: string; uncommitted: boolean; author: string; time: number; subject: string };
/** What a blame holds: the file's lines and, for each, the index in `commits` of its commit. */
export type BlameBody =
  | { kind: "lines"; commits: BlameCommit[]; lines: string[]; owners: number[] }
  | { kind: "binary" }
  | { kind: "tooLarge" }
  | { kind: "missing" }
  /** A worktree's file that is deleted on the disk. */
  | { kind: "deleted" };
export type FileBlame = { path: string; body: BlameBody };

/**
 * What `file_diff` compares one file in: a worktree's working tree against its HEAD (the
 * Commit tab; `untracked`: read from the disk, every line added), or commit `to` against `from`
 * (null: the empty tree): a commit against its first parent, Committed on branch from the merge base.
 */
export type DiffSource = { kind: "worktree"; worktree: string; untracked?: boolean } | { kind: "commits"; from: string | null; to: string };
/** A line of a diff: `old`/`new` its number on each side (null on the side it is not on, and for a note); `cr`: it ended in CR LF. */
export type DiffLine = { kind: "context" | "add" | "del" | "note"; old: number | null; new: number | null; text: string; cr?: boolean };
/** A hunk: git's `@@ -oldStart,oldLines +newStart,newLines @@ header`, and its lines. */
export type DiffHunk = { oldStart: number; oldLines: number; newStart: number; newLines: number; header: string; lines: DiffLine[] };
/** What a file's diff holds (see the core's `DiffBody`). */
export type DiffBody =
  | { kind: "text"; hunks: DiffHunk[]; truncated: boolean }
  | { kind: "binary" }
  | { kind: "tooLarge"; size: number | null; canShow: boolean }
  | { kind: "noText" }
  | { kind: "submodule"; old: string | null; new: string | null }
  | { kind: "unchanged" }
  | { kind: "missing" }
  | { kind: "notGiven" };
/** One file's diff (`file_diff`, `patch_diff`). */
export type FileDiff = {
  path: string;
  oldPath: string | null;
  status: FileEntry["status"];
  oldMode: string | null;
  newMode: string | null;
  similarity: number | null;
  additions: number;
  deletions: number;
  conflicted: boolean;
  body: DiffBody;
  /** The ticket its syntax colours wait under (`api.diffSyntax`), when they are being worked out. */
  syntax?: number;
};

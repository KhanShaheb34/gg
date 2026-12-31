# Using gg

A reference to what gg does and how it behaves, for when the [README](../README.md)'s
overview is not enough. On Windows and Linux, Ctrl stands for ⌘ throughout.

## The basics

- Open a repository folder with ⌘O, by dropping the folder on the window, or by launching the
  app with the folder as its argument. Open tabs come back at the next start, and the window
  opens where and as large as it was left (maximized too; on a display that is gone, where
  the system puts it).
- The tab bar's **+** (⌘T) opens a menu under it: **Open folder…** (as ⌘O), your recent
  repositories (type to filter them; one already in a tab says so, and choosing it shows that
  tab), and **Clone**, from a link or one of your repositories. A link typed or pasted there
  becomes the Clone row. ↑/↓ and Enter choose, Esc closes and the focus goes back where it was.
- **Clone repository…** (⇧⌘O, on the start page, in the + menu, or File › Clone Repository…)
  has two ways in:
  - **Link**: an `https://` or `ssh` address (`git@host:owner/name.git` too), or `owner/name`
    for GitHub, cloned by the protocol `gh` is set to use there (`https` without `gh`). A
    GitHub page's address (a pull request's, a file's) stands for its repository, and a pasted
    `git clone …` command line is read for its link. What the link names shows under it as
    you type. A link that starts with `-`, a `transport::` address (`ext::` would run a
    command), a folder on this computer (`file://`) or a link with a password in it is refused
    before anything runs; the link is handed to git after `--`, with only the https, http,
    ssh and git transports allowed.
  - **Your repositories**: the repositories `gh` lists for your account on github.com (those
    you own, collaborate on, or reach through an organisation), most recently pushed first,
    the 100 most recent at most (the list says so when there are more: paste the link of
    another). Each shows its owner, a lock when private, fork or archived, its description and
    when it was last pushed. Type to filter, ↑/↓ to choose, Enter to clone. The list is kept
    while gg runs (the refresh button asks `gh` again). Without `gh`, signed out, past the
    rate limit or offline, the list says so as the Pull requests page does; a link still
    clones, with git alone.
  - A repository gg already has (open in a tab, or among the recent ones, by its remotes) is
    marked **Open** or **Cloned** and is switched to or opened instead of cloned again.
  - Under either way: **Into** (the folder from Settings → Cloning, `~/Developer` on macOS and
    `~/Projects` on Windows and Linux by default; **Choose…** for another) and **Folder name**
    (the repository's, yours to change), with the path it makes. A folder there that is not
    empty is refused, with why, before anything starts; a missing parent folder is made only
    when the clone starts.
  - While git clones, its own progress (the phase, the percent) shows with **Stop** (or Esc),
    which ends git and takes away what that clone made, nothing else. Done, the repository
    opens in a tab of its own and joins the recent ones. A failure (no such repository,
    credentials, no connection, a full disk) says what happened, with git's output folded
    under it, and leaves everything as typed for another try.
- ⌘1…⌘8 go to a tab, ⌘9 to the last one, Ctrl+Tab / Ctrl+Shift+Tab to the next or previous
  one; ⌘W closes the tab (with no tab open, the window) and ⌘⇧T reopens the tab closed last,
  where it was (File › Reopen Closed Tab). On a focused tab, ←/→ move and
  Delete closes it. With more tabs than fit, the strip scrolls (the active tab is always in
  view) and **»** after it lists the tabs out of view with their folders.
- Drag a tab along the strip with a mouse, trackpad or pen to put it elsewhere (Escape
  mid-drag puts it back; held at the strip's edge, it scrolls along), or move the focused tab
  with ⌘⇧← / ⌘⇧→. The order comes back at the next start.
- In the graph: ↑/↓, Page Up/Down, Home/End select commits; Esc clears the selection.
  Clicking a short hash copies the full one; ⌘C (Ctrl+C) does too for the selected commit
  (not while text is selected). A copy says "Copied" beside what was copied. Beside a subject, a long branch or tag name is cut
  in the middle and gives way before the subject does (never the current branch or a short
  name like `main`); past two labels the rest fold into **+k**; each tooltip has the whole name.
- ⌘F searches subjects, authors and hashes (Enter / Shift+Enter: next / previous hit),
  ⌘⇧F fetches from all remotes, ⌘R re-reads the repository. On Windows and Linux, Ctrl
  stands for ⌘.
- The bar above the graph is for actions: the branch picker, which branches the graph shows
  and what else (Show all, View), search, the branch's pull and push counts, fetch, refresh,
  the command log and the side panel.
  The repository's name is on its tab. The status bar along the window's foot is for
  information: the active worktree's folder (home as `~`, cut in the middle when long, in
  full in its tooltip; a click offers Copy path and Reveal in Finder, Show in File Explorer
  on Windows, Open containing folder on Linux) and when the repository was last fetched, by
  gg or anything else (a terminal, a pull, another app): "Fetched 2 min ago", the moment in
  its tooltip. That comes from git's `FETCH_HEAD`, so it says nothing until there is a fetch
  to go by (a fresh clone has none; a fetch that fails does not count). View › Status bar
  hides the bar, for every repository; the choice is remembered.
- The command log (⌘⇧L, or the terminal button in the toolbar) shows the git commands the app
  ran for the repository: each operation under its title, with each command's line, time,
  duration, exit code and output; "Background reads" adds the reads the app makes by itself.
  "Show log" on a failed operation's notice opens it there. Credentials in URLs
  (`https://user:token@host/…`) are shown as `***` here and in every message, notice and
  error the app shows from git.
- A conflict banner above the graph shows when git stops in a merge, rebase, cherry-pick or
  revert (started in the app or in a terminal): what is coming in, each conflicted file
  ("Conflict markers", "Check this file" for one with no markers to go by, "Resolved, ready to
  stage", which Continue stages; the Commit tab says each file's state the same way; a file
  opens in your editor from there), Abort…, Open in editor and Continue…. Continue is enabled
  once every file is resolved; "Continue anyway…" goes ahead after listing what is not. The
  app never edits a conflicted file. When the commit being applied has no changes left (they
  are already there), the banner and the notice of the continue offer "Skip this commit"
  instead (rebase, cherry-pick, revert). Skip leaves out that commit only: if git has moved
  on to another, it is refused. Skipping a rebase's commit puts every tracked file back as
  HEAD has it, so with other uncommitted changes it asks first, listing them.
- Opening a folder of another worktree of a repository already open shows that
  repository's tab with that worktree made active (if an action is running there, a notice
  says the tab still works where it was).
- Git 2.36 or newer is needed. With an older one the app says so once, when it starts:
  repositories do not open until git is updated.
- git is looked up on your login shell's `PATH` (read when the app starts), falling back
  to the app's own `PATH`, so a git your shell finds is the one used even when the app is
  started from the Finder.
  When `gh` is not found there, or your shell was too slow to answer at the start, the shell
  is asked again while the app runs: no restart is needed.

## Worktrees, committing and pull requests

- The side panel (⌘B, or the button at the right of the toolbar, which counts the files to
  commit) has three icon tabs, **Commit** (with a dot when there are files to commit),
  **Pull request** and **Worktrees**, and opens on the one last used in the repository (←/→
  move between them).
  Worktrees lists the repository's worktrees as git does, including ones made in a terminal or
  by another tool: each with its branch, its uncommitted
  changes (kept up to date as files change), how it stands with its upstream, and what is
  unusual (locked, folder missing, a merge stopped there). In a window narrower than 840 px
  the panel lies over the graph. The **active** worktree, where every action
  runs, is marked there; its branch is at the top of the window (it opens the branch picker;
  while the panel is hidden, the worktree count beside it shows the panel) and its folder in
  the status bar at the foot; double-click another (or "Make active")
  to switch. ⌘⌥1…⌘⌥9 switch to a worktree by its place in the list (Ctrl+Shift+1…9 on
  Windows and Linux).
- **Add worktree…** (the panel's + or menu, or a branch or commit menu) makes a folder for a
  new or existing branch, by default beside the repository in `<repo>.worktrees/<branch>`
  (set the pattern in Settings).
- **Delete…** removes a worktree. A clean one goes after one plain question (files git
  ignores, if any, are listed in it); one with uncommitted changes (edits to files marked
  `assume-unchanged` or `skip-worktree` included, which `git status` does not show), untracked
  files or commits on no branch needs a red confirmation listing them. One holding another
  worktree or repository inside it, at any depth, is refused, and so is one with submodules
  (git does not delete it; the notice says what a forced delete in a terminal would lose).
  Its branch is deleted only if you tick that. **Prune** forgets worktrees whose folder is
  gone, after a confirmation naming them; if you moved a worktree's folder, run
  `git worktree repair <new path>` instead.
- The **commit panel** (the Commit tab; ⌘K, or a worktree's change count) commits the files
  you tick in the active worktree. A file's **box** ticks it (Space from the keyboard); a click
  anywhere else on its row, or Enter, shows its changes where the graph is (below). Opened from another worktree's change count or menu, it
  lists that worktree's files under a line naming it, with a button back to the active
  worktree's, and offers to make it active. **Commit & Push** sends the commit to the
  branch's upstream; when a merge
  is being concluded, git's message for it is filled into an empty field (and taken out again,
  if you left it as it was, once the merge is aborted). With nothing ticked (and no conflict),
  **Commit with no changes** makes an empty commit
  (`git commit --allow-empty`), with or without the push. The notice after a commit offers the push.
  **Amend last commit**, a box under the buttons, makes the commit take the place of the last
  one instead: the field takes that commit's message (what you had typed comes back if you
  untick it), the button says **Amend**, the ticked files join that commit's changes, and
  with none ticked only its message changes. An amend is not pushed from here; when the
  commit is already on a remote, a red confirmation says so first.
  Right-click a changed file for **Stash changes…** and **Discard changes…**: of that file,
  or of every ticked file when it is one of several ticked (the item then says how many).
  The stash holds only those files; Discard puts them back as the last commit has them
  (a new file is deleted) after a red confirmation, and its notice offers **Undo**.
  After a commit the tab stays: with nothing left it says "All changes committed", with the
  branch's committed files open under it. Escape in the message moves to the file list (the
  tab stays); Escape there goes to the worktree list. The tab's ⋯ button offers **Stash
  changes…**. A file list that cannot be read says so once, with Retry, keeping the list read
  before. At the least window size the message scrolls in its own region so the buttons stay
  in the panel.
  Under the message, **Committed on branch** (with how many files) lists, read-only, what the
  branch checked out there changes in its own commits: from where it left its base
  (`git merge-base`) to its last commit, the working tree's changes left out. The base, named
  in the header ("vs origin/main"), is the base branch of the branch's open pull request, on
  the repository the pull request goes to (in a fork, `upstream/main` rather than the fork's
  copy); without one, the base the pull request form offers the branch (below). Each file shows its name, its folder, the lines added and removed (none
  for a binary file: "binary") and its status (M, A, D, R; a rename is one row, its old path beside it);
  the first 500, then how many more ("binary" for a binary file, as the details say it). A
  file's row shows its changes over the branch's commits (below); its menu (a right-click)
  shows them too, copies its path, or opens it in your editor or the file manager when it is
  in the active worktree, as a file's menu does in the Commit tab, a commit's details and a
  pull request's Files changed (there, Copy path only). There is no such section when HEAD is detached, on the default branch itself
  (unless you picked a base for it; the remote's `HEAD`, else gh's default branch as gh last
  said it for the form, else `main` or `master` on the remote: a repository pushed with
  `git push -u origin main`, never cloned, has no `HEAD` for its remote), when no base is
  known, or when the branch changes nothing. It starts closed while the
  worktree has changes to commit and open while it has none; a click on its header holds only
  until that changes (changes appear, or are all committed), then the default applies again;
  it is not remembered when gg restarts. It is read again only when the branch's commit, the
  base or the base's commit moves (or a better base comes into reach, such as the pull
  request's base once fetched, or a branch on the remote moves, which may make another the
  nearest), never for a file written. A read that fails keeps what was
  shown and says why in one line, with Retry. Known limit: if the app quits or
  crashes between making a commit and updating the staging area (during a slow
  `post-commit` hook, say), the staging area still holds the committed files as they were
  before the commit, so `git status` shows staged changes that would undo it; `git reset`
  puts the staging area back as HEAD has it (your files are not touched).
- **A file's changes** (read-only) show where the graph is, in place of it, while the toolbar
  and the side panel stay, so you can click through a list's files and the changes follow.
  They open from the Commit tab (a file against the branch's last commit: what a commit of it
  would record, an untracked file every line added), a commit's files in its details (against
  its first parent, said quietly for a merge; a root commit against nothing; a stash, a commit
  in the graph, too), Committed on branch (over the branch's own commits), a pull request's
  Files changed (from the lines GitHub gives with the list, followed when it is read again;
  GitHub omits the lines of large or binary files, and can omit a renamed file's, and the view
  says when it did; a rename with no changed line says that instead), and a file row's menu (**Show changes**, first). The
  file's row is marked as the current one. The header has its status letter, its path (cut in
  the middle; a rename as old → new), the lines added and removed, the previous and next file
  of its list (**[** and **]**), Copy path, Open in editor, **Wrap** (long lines wrap instead of
  scrolling sideways; kept in the settings) and Close (Esc, which puts the focus back on the
  list). Each line has its number before and after, a + or − (not only the colour), its text
  in the monospace font, tabs at four columns; the part of a line that changed against the line
  that replaced it is marked more strongly, trailing whitespace on a changed line is marked,
  and where changed lines mix CR LF and LF the CR shows. Hunks are quiet separators with the
  function git names; **N** and **P** go to the next and previous one. Text can be selected;
  ⌘C copies the lines' own text, without numbers or markers (⌘A, every line). Code is
  coloured by its language, found by the file's name and extension (else a script's `#!`
  line): Rust, TypeScript and TSX (JSX too), JavaScript, Svelte, Vue, JSON, YAML, TOML,
  Markdown, HTML, CSS and SCSS, Python, Go, Java, Kotlin, Swift, C and C++, C#, Ruby, PHP,
  shell scripts, SQL, Dockerfiles and Makefiles; other files stay plain. Each side of the diff
  is coloured whole from its first line, so a line inside a comment or a string that started
  above a hunk is coloured as one (a pull request's file only has GitHub's lines: each hunk is
  coloured from its own first line, which can be wrong at its top). The colours come a moment
  after the lines (the first rows' first), without moving anything; a file the pointer rests on
  in a list, and the files before and after the one shown, are coloured ahead, so they open
  coloured; a file larger than 1 MB or 20,000 lines, one with
  a line longer than 4,000 bytes (minified code), or one that takes more than 1.5 s to colour
  stays plain. They are a few calm inks, comments quieter than the code, each readable on the
  added and removed tints; colour is never the only sign of a change (the + and − stay).
  **Syntax colours in diffs** (Settings › Appearance) turns them off: then no colouring work is
  done at all. A binary file, one too large to show at once (with its size, and **Show
  anyway**), one with no line changed (a rename, a mode, an empty file), a file made a link (both
  sides shown), a submodule moved, a
  file with conflicts (the working tree's lines, with git's markers), and one with no changes
  any more (committed, put back: in the Commit tab the next file takes its place) each say so
  in a line. A Commit tab file is read again when it changes on disk or the repository moves,
  the view staying where it was (a read that fails then says so over the lines, with Retry).
  An untracked file is read only inside its worktree: a folder on its way that is a link is
  refused, and a file that is a link shows its target. Closing returns to the graph as it was; each repository tab
  keeps its own, while you are on another. gg runs git for it with none of the repository's
  programs (no external diff, text conversion, filter or pager) and writes nothing into it.
- The **Pull request** tab (⌘⇧P) needs `gh`, signed in. It is about one local branch: the
  active worktree's, as it changes, or the one whose menu's **Create pull request…** (a
  branch's or a worktree's) showed it; then a line at the top names that branch, with a
  button back to the current one. With an open pull request, it shows its number, state
  (open or draft), **Open in browser** and **Copy link** as named icons, the title, who opened
  it and when, base ← head (and "as of …"
  when the list may be out of date; the tab's Refresh loads it again). Below, what
  `gh` says of it now: a status line (Ready to merge, Checks running, Checks failing,
  Conflicts with or Behind its base, Blocked, Draft, Merged; Approved, Changes requested,
  Review required); its **description**, drawn as the comments are (below), its first lines
  then **Show more**; its **Checks**, summed up ("1 failing · 2 passing"), open while one fails
  or runs (your own choice wins once made), failing first, each with how long it took or has
  run and its page; and its **Comments**: the conversation, review summaries and review
  threads on the code (path:line, Resolved, Outdated, with their replies), oldest first, with
  an All / Humans / Bots filter. A resolved thread, and any comment longer than about a dozen
  lines, starts shortened (**Show more**). A comment is drawn from its Markdown without its
  HTML: HTML comments are dropped, `<details>` stays a closed disclosure, `<a href>` is a link
  like Markdown's, other tags keep only their text, and no image or anything else is loaded
  from the web. An image shows as its alt text, small and muted (its tooltip says it is not
  loaded); one whose alt text only repeats the text or link beside it (a bot's "Ready" badge
  before "Ready") shows as nothing; one that is all of a link (a bot's button) shows as that
  link, its alt text as its words; one with no alt text (a decorative icon) shows as nothing, or
  as "image" when it is all of a link. A link to an `https://` address opens in your browser (its address
  in its tooltip), anything else is text; a very long comment is cut, with a way to GitHub.
  You can answer from there too. Under a review thread's replies, a quiet **Reply…** line
  grows into a box when you click it; **Reply** (or ⌘↩, Ctrl+Enter elsewhere) sends what it
  holds, and only that does: Enter is a new line, and Reply is off while the box is blank or
  sending. Beside it, **Resolve** resolves the thread; a resolved thread shows folded (its
  first lines, its replies behind **Show more**, as on GitHub), with **Unresolve**, and its
  reply box once shown whole. At the end of the comments, **Add a comment…** comments on the
  conversation the same way (**Comment**). What GitHub says you may not do is not offered: no
  reply box on a thread you cannot reply to, no Resolve or Unresolve without the right to,
  no comment box when the repository is archived or the conversation locked to you. Once
  `gh` has it, the checks and comments are loaded again (what was shown stays meanwhile), the
  reply shows in its thread and the box is emptied. If it fails, what you wrote stays in the
  box and the reason shows under it, with Show log. Esc in a box leaves it for its thread (or
  the Comments section), what you wrote kept; the next Esc does what Esc does there (on a pull
  request's page, back to the list). What you write is kept per thread, through the other
  tabs and other commits, and across a quit or an update (in gg's config folder,
  `drafts.json`, never in the repository), until it is sent or you click **Discard** beside
  it. A commit message (per worktree) and a pull request's title and description (per branch)
  are kept the same way; one that comes back says "Kept from before gg was closed", with
  Discard. A draft untouched for 30 days goes, and at most 200 are kept. The checks and comments
  are asked of `gh` when the tab shows the pull request, on Refresh, after the list reloads
  and after a push of the branch, and every 15 s only while a check runs, the tab shows and
  the window is in front (never more than once every 10 s per pull request). A failure keeps
  what was shown, saying when it was read, and says what went wrong in a few words (GitHub's
  rate limit was reached, GitHub could not be reached, gh is not signed in…) with Retry and
  `gh`'s own words under Details. The tab's icon has a dot while its
  pull request's checks are known: red when one fails, amber while one runs, green when all
  passed (its tooltip says which). Until the first list of pull requests has loaded, the tab
  says it is looking for one ("Looking for a pull request…", under the branch's name) rather
  than offering to make one; a pull request found then shows at once, its checks and comments
  following. What you typed in the form is kept meanwhile. Without one, it shows
  the form: a title made from the branch's name, as Orca makes it (its part after the last
  `/`, `-` and `_` read as spaces, the first letter capitalised: `sam/fix-login-error-wording`
  gives "Fix login error wording"), a description listing its commits, the branch it goes
  into, and **Create as draft**. The branch it goes into is, by default, the branch's own
  base on the repository pull requests go to: the one its last pull request went into (kept
  per branch), else the branch it was created from (git's own records of it, read only: the
  branch's reflog, or HEAD's when it was made with `switch -c` or in gg), else the nearest
  branch on that remote by history (fewest commits between them, the default branch on a
  tie), and only one the remote has; else the repository's default branch (gh's), the
  remote's `HEAD`, `main` or `master` on the remote, `main`. For the default branch itself
  (the remote's `HEAD`, else gh's default branch as gh last said it, else `main` or `master`
  on the remote) only the base you last used for it counts, never where it came from or
  its history; the tab says there is nothing to open a pull request into. You can pick any
  other. The button pushes the branch first when
  it needs to, and the line above it says where. What you type is kept per branch while gg
  runs, whatever else you look at, until the pull request is made. A failure stays in the
  tab, with Show log. It says plainly when none can be made: HEAD detached, no remote, a
  remote not on GitHub, the default branch. Without
  `gh`, or signed out, it says how to fix that, and meanwhile pushes the branch and opens
  GitHub's compare page. After a push you ask for (Push, Commit & Push, a notice's Push) of a
  branch with no pull request, other than the default branch, the tab shows by itself,
  without taking the focus (turn this off in Settings › Pull requests). Open pull requests
  show as markers beside their branches and worktrees, loaded with each fetch (at most once
  a minute); a marker opens gg's own page of the pull request, as the Pull requests page does
  (⌘-click, Ctrl-click elsewhere, opens it in the browser). What gg asks `gh`: `gh pr list` for the open pull requests (and a branch's,
  with `--head`), `gh repo view` for the default branch, `gh pr create` for a new one, `gh
  auth token --hostname` whether a host other than github.com is GitHub (its answer never
  read), `gh pr view <number> --json …` for one's
  description, merge status, checks, comments and reviews, and `gh api graphql` with one read-only query
  for its review threads (and what you may do to each); each names the repository. For a
  repository with no remote, Create repository on GitHub… asks `gh api graphql` once (read
  only) for the accounts you can create a repository under, and only on its button runs `gh
  repo create` (see Actions). Only when
  you click Reply, Resolve, Unresolve or Comment: `gh api graphql --input -` for a reply (the
  query and your text sent to `gh` as JSON on its input), `gh api graphql -f query=… -f
  thread=<id>` to resolve or unresolve, and `gh pr comment <number> --repo <repo> --body-file
  -` for a comment (your text on its input), on the repository the pull request is read from
  (for a fork's, the base repository); each is in the command log. The app never reads or
  stores a GitHub token. Note that `gh`, by its
  own design, sends a token it finds in your environment (`GH_TOKEN`, `GITHUB_TOKEN`) to
  github.com and to any `*.ghe.com` host (GitHub's own enterprise cloud): a repository whose
  remote names a `*.ghe.com` host gets gh's requests with it. gg removes the enterprise
  token variables (`GH_ENTERPRISE_TOKEN`, `GITHUB_ENTERPRISE_TOKEN`) for every host other
  than github.com, but leaves these two to gh.
- **The Pull requests page** (its icon at the left of the tab bar, ⌘0 or ⌘⇧I; Ctrl+0
  or Ctrl+Shift+I on Windows and Linux) is about you rather than one repository, and works with no repository
  open. It lists, in three groups, your open pull requests, those waiting for your review
  (asked of you or of a team you are in), and those you are mentioned in or assigned to; each
  pull request is in one group only, the first that has it, and one of the third says which of
  the two it is. Each row: its title, its repository (`owner/name`; left out when grouped by
  repository, whose heading names it), its number, who opened it and when it last changed, and
  its review decision (Approved, Changes requested, Review required), and how many comments it
  has, counted as GitHub's own list counts them (conversation and review comments; past 999 it
  reads 999+, its tooltip saying the number; nothing for none). Each row starts with the
  pull request's state as an icon, in a column of its own, its colour saying what it needs:
  red when something needs attention (checks failing, a conflict with its base, changes
  requested), amber while checks run, green when they all pass, grey when there are none to
  speak of; a draft's is the draft icon, muted; a pinned one merged or closed since has the
  merged or closed icon. The icon's tooltip says why in words ("Checks failing · merge
  conflict", "Checks running", "Draft · checks failing"…), so the colour is never all there is
  to it. A dot on that icon, and a bolder title, say something happened since you last opened
  that pull request in gg: it showed up since (one of yours never counts as new), or it has
  more comments or reviews (unless the latest is yours), or, on someone else's, new commits;
  the icon's tooltip says which of these it is. When you point at a row (or select it), **Open
  in browser** and the pin show at its end; their room is kept, so nothing beside them moves.
  The first time the page loads, what it lists is the starting point: nothing is marked. A
  dot on the page's button says some row has one. What was seen is kept in gg's own config
  folder (`pr-inbox.json`, with the list as last loaded and the folder you last cloned into),
  never in a repository. The page's button is the pull request icon alone, at the left of the
  tab bar, before the repositories' tabs; while the page shows it is highlighted, and a dot on
  it says some pull request has something new.

  **Group by** in the page's header arranges the list by **Role** (the three groups above, the
  default), by **Repository** (each repository with its newest first), or by **Status**, what
  needs attention first, by the same rules as the icons: Needs attention (checks failing, a
  conflict, changes requested), Checks running, Checks passing, No checks, Drafts (and Not read
  yet, for a moment, before a row's details come). The choice is kept in gg's config. A pull request not updated for more than a month
  (by when it was last updated, never when it was opened) is *old*: by role or status, the old
  ones leave their groups for one section at the very end, **Older than a month**, with their
  count, folded until you open it; by repository, each repository's old ones are behind **Show
  N older**, and a repository whose pull requests are all old is left out, behind **Show N more
  repositories** at the end. What you unfold stays unfolded while gg runs.

  **Pin** a pull request to keep it at the top: the pin on its row (it shows when you point at
  the row or select it), **P** on the selected row, **Pin to top** in its menu (right-click,
  Shift+F10 or the menu key), or **Pin** on its page. Pinned ones are in a **Pinned** section
  first, in every grouping and whatever their age, and not again below. Pins are kept in gg's
  config across restarts; one that is merged or closed since (no list has it any more) stays,
  with its state, until you unpin it.

  The list as last loaded shows at once, even after a restart; `gh` is asked again behind it,
  the Refresh button turning meanwhile, and only while the page shows: when it opens (unless
  it was asked in the last 30 seconds), when the window comes back to the front (unless in the
  last 2 minutes), and on Refresh (or ⌘R on the page); the core never asks more than once
  every 10 seconds. What gg asks, in two steps so the list shows as soon as it can: first one
  `gh api graphql` per GitHub host, with one read-only query of four searches (`author:@me`,
  `review-requested:@me`, `mentions:@me`, `assignee:@me`, open pull requests in repositories
  that are not archived, the newest 100 of each; when a group has more, the page says the
  newest 100 are shown) asking only what a row's text needs; the rows show then. Then one more
  read-only `gh api graphql` per host, by the rows' ids (100 at most each), for the state,
  checks, review decision, comment count and activity of the rows that show: pinned ones and those not old;
  an old one's only when it is unfolded. What was read stays in gg's config with the list, so
  the next time the page opens it shows everything at once. The hosts are
  github.com and the GitHub hosts of the open repositories' remotes, as the Pull request tab
  tells them (github.com and `*.ghe.com` by name, another host only when `gh` has credentials
  stored for it), and those of the last load while they still are; each is asked as the
  account `gh` has active there, and the page names it ("@octo"). Without a list it says why
  in one box, with Refresh: `gh` not installed (with a link to get it), not signed in, GitHub's
  rate limit reached, GitHub not reachable, an empty list, or `gh`'s own words. A list loaded
  before stays when a reload fails, "as of 14:05", with a quiet line naming the host and why.
  Rows are drawn only where you look, so hundreds scroll as smoothly as ten; in a narrow
  window each row keeps one line. The list's scroll bar is at the window's edge (the rows are
  centred), as the pull request's page's is. In the list, ↑ ↓, Page Up/Down, Home and End move
  the selection (through the pull requests and the rows that fold and unfold), Enter opens it
  (or folds), O opens it in the browser and P pins it. The selection shows only while the list
  has the focus: Escape, or a click on no row, puts it away, and the keys go on from it.

  A pull request opens on a page of its own, never in a repository's side panel (that
  repository may be on another branch): what the Pull request tab shows (its state, branches,
  checks, comments and reviews, with reply, resolve and comment, Open in browser and Copy
  link), read and written with the same `gh` commands, naming its repository; and, under the
  checks (in the Pull request tab too), **Files changed**: the files it changes, named only (no diff), as the Commit tab's
  Committed on branch lists them (status letter, folder, a rename's old path, lines added and
  removed, the count and totals in the header), read with `gh api --paginate
  repos/<owner>/<name>/pulls/<number>/files` (every page; GitHub lists 3,000 at most, and the
  section says so when there are more). It folds like Checks; closed when there are more than
  50. The page opens with the focus on itself, so ↑/↓, Page Up/Down and Space scroll it. Esc, ⌘[ or ⌘← (Ctrl on Windows and Linux; not ⌘← in a text field, where it moves the
  caret), or the **‹** at the top, goes back to the list where you were; ⌘] or ⌘→ goes forward
  again to the pull request you just left. Its pin is an icon beside the other buttons. The page
  keeps its place while gg runs: going to the repository (or its worktree) and back to the
  Pull requests page shows the pull request you left, and Esc from there goes back to the list
  as you left it. When its repository is
  open in gg (a remote of a tab's repository names it, by its address), **Go to repository**
  shows that tab, and a second button checks out its branch there, only when you click it,
  with gg's own checkout and its confirmations (uncommitted changes, a merge in progress):
  **Check out** a local branch of that name, or the remote's branch as a new local one that
  tracks it; **Fetch and check out** when the branch is not fetched yet (it is fetched into a
  local branch of that name, then checked out); **Go to its worktree** when another worktree
  has it checked out; **Checked out** when it is the current branch. A fork's branch is
  offered only when a remote names the fork (and a local branch of that name only when it
  follows that remote's). When the repository is not open, **Clone and open…** opens the Clone
  dialog for that repository (see [The basics](#the-basics)): it is cloned by the protocol
  `gh config get git_protocol` says for the host, into the folder from Settings → Cloning.
- **Generate with AI**: the sparkle beside the commit message (⌘G in it) writes a commit
  message from the ticked files; beside a pull request's title (⌘G in the title or the
  description) it writes the title and description, and whether it looks like a draft, from
  the branch's commits and diff since the base you chose (the base stays yours). It runs the
  AI command-line tool you installed and signed in to, Claude Code or Codex (Automatic takes
  Claude Code when both are there), with your own account; its tooltip names the tool and the
  model ("Generate with Claude Code (haiku)"). While it writes, the button is a spinner and
  the field is locked; Cancel (or the spinner, or Esc in the field) stops the tool. The text
  replaces what the field held: **Undo** beside it, or ⌘Z in the field, puts that back until
  you edit the new text. Nothing is committed or created by it. With nothing ticked, or a
  branch with no commits ahead of its base, the button says so in its tooltip. Without either
  tool, the button stays, quieter, and says so when clicked, with links to install one and
  **Check again** (which reads your shell's `PATH` again, so a tool installed since gg started
  is found). Before a tool's first use, a small notice says what is sent and to whom; it is
  asked once per tool. When the tool fails, the field says why with the next step: not signed
  in (run `claude`, or `codex login`, in a terminal: **Open terminal**), a usage limit reached
  (the tool's own words), a model it does not know (**Settings**), no answer within 90 s, or
  anything else in the tool's words, with **Try again** and **Show log** (the generation is an
  operation in the command log: the git it read with, and the tool's command line and answer;
  never the prompt or the diff). The prompt (gg's default, from Orca) has the branch's name,
  the files and their diff, cut to about 200 KB with a note of what was left out; binary files
  are named, never read. The tool runs in a temporary folder, never in the repository, with
  no tools (Claude Code) or with its commands, web search and your `config.toml` (its MCP
  servers, profiles and model) off in its
  read-only sandbox (Codex), and keeps no session.
- **Settings** (⌘,): theme (system, light or dark), date format, background fetch, the
  editor and terminal the worktree menu opens, the worktree location pattern, whether a push
  shows the Pull request tab, Generate with AI (the tool: Automatic, Claude Code or Codex,
  each shown with its version or Not installed and a link to install it; each tool's model,
  by default `haiku` for Claude Code and Codex's own for Codex (gg runs Codex without your
  `config.toml`, so a model set there is not used: set it here), from a short list or typed;
  the two prompts, with their variables and Reset to default), and the `gg` command. **?**
  lists the keyboard shortcuts.

## Switching branches

The branch picker (⌘P, Ctrl+P on Windows and Linux, or a click on the branch name at the top
of the window) works on the active tab's repository, in its active worktree.

- It lists the local branches, then the remote ones (whether or not the graph shows remote
  branches), each group newest commit first. Each row shows the branch, how long ago its
  last commit was made, and on a second line that commit's author and subject. The branch
  checked out is marked with a ring; one checked out in another worktree says "in worktree
  *folder*".
- Typing keeps the branches whose name contains the text, ignoring case, anywhere in it
  (`log` finds `feature/login` and `origin/backlog`); the matching part is marked. A branch
  named exactly as typed comes first. ↑/↓, Page Up/Down and Home/End move, Enter (or a
  click) chooses; typing puts you back on the first row.
- **A local branch** is checked out as its menu's **Check out** does: one behind its upstream
  asks whether to fast-forward it first. **The current branch** just closes the picker. **A
  branch checked out in another worktree** makes that worktree active instead (no git runs).
- **A remote branch** checks out the local branch of the same name if there is one (`origin/x`
  → `x`); otherwise it makes that local branch, tracking the remote one, and checks it out.
- **Create new branch ‘*name*’** makes the branch typed at HEAD and checks it out (one
  `git checkout -b`). It is the first row when no branch matches, so a new name and Enter
  are all it takes. A name that is a local branch's offers that branch instead. A name git
  would refuse says why under the row and in red under the field, and nothing runs. With the
  field empty, **Create new branch…** asks for the name in the same field.
- **Create new branch from…** lists HEAD and the branches to start from, filtered the same
  way; choosing one makes the branch there (at that commit; a remote branch chosen is not
  made its upstream) and checks it out, asking for the name first if none was typed.
- **Pasting** into the field makes the text a branch name: the ends trimmed, lower case, and
  each run of spaces one dash, so `Message posted to   Zoom` goes in as
  `message-posted-to-zoom`, at the cursor, after what you typed. The branch-name fields of
  dialogs (Create branch here…, Rename…, and the others) do the same; what you
  type is left as it is.
- Esc, or Backspace in an empty field, goes back a step; Esc in the first step closes the
  picker, as does a click outside it.
- Uncommitted changes in the way, conflicts, a merge or rebase in progress, an action already
  running: the same notices and refusals as the same checkout from the graph.

## Actions

Right-click a commit, a branch or tag label, or a stash (or press the menu key or Shift+F10
on the selected row) for its menu. Items that cannot run say why when you point at them
(for example "HEAD is detached: there is no current branch").

| On | Items |
| --- | --- |
| A commit | Check out this commit · Create branch here… · Create tag here… · Cherry-pick… · Revert… · Reset *current* to here (Soft, Mixed, Hard) · Edit commit (Edit message…, Squash into the commit before…, Move up, Move down) · Copy hash · Copy message |
| A local branch | Check out · Rename… · Delete… · Merge *it* into *current*… · Rebase *current* onto *it*… · Push… · Pull · Copy name |
| A remote branch | Check out as a local branch… · Fetch into a local branch… · Merge *it* into *current*… · Delete from *remote*… · Copy name |
| A tag | Push… · Delete… · Copy name |
| A stash | Apply · Pop · Create branch from stash… · Drop… |
| The uncommitted row | Stash changes… |
| A changed file in the Commit tab | Show changes · History and blame… · Copy path · Open in editor · Open containing folder · Stash changes… · Discard changes… |
| A file of a commit, a stash or Committed on branch | Show changes · History and blame… · Copy path · Open in editor · Open containing folder |

- **Edit commit** changes a commit the branch checked out already has. **Edit message…**
  opens its whole message to rewrite. **Squash into the commit before…** makes the two one
  commit with the changes of both, under a message you write (it starts as the two
  messages). **Move up** and **Move down** swap it with the commit after or before it. None
  of them touches your files or what is staged: the commits from the edited one to the
  newest are made again with the same changes, authors and dates, and the branch then points
  at the new ones. They work above the last merge on the branch, up to 200 commits back; a
  move that would need a conflict resolved is refused, with nothing changed (Move needs git
  2.40). When any of those commits is already on a remote, a red confirmation says so first
  (the next push then has to be a force push).
- **Undo** is on the notice of what can be taken back, for as long as the notice shows: a
  commit or an amend (its changes are staged again), an edited message, a squash, a move, a
  merge, a pull, a rebase, a cherry-pick, a revert, a reset, a deleted branch, a dropped
  stash and discarded changes. It puts the branch back where it was, and runs only if nothing
  has moved since: after anything else, it says so and changes nothing. A push is never
  undone.
- **History and blame…** on a file opens a sheet about that one file. **History** lists the
  commits that changed it, newest first, through its renames (the commit that renamed it
  says what it was called before); a click on one, or Enter, goes to that commit in the
  graph and shows the file's changes in it. **Blame** shows the file's lines with, beside
  each run of lines, the commit that last changed them (its short hash, author and date;
  the subject in the tooltip); a click on it goes to that commit. Opened from the Commit
  tab it is the file as it is on disk, lines not committed yet saying so; from a commit,
  the file as that commit has it. The newest 500 commits and files up to 50,000 lines are
  read; a binary file says it has no lines to blame.
- **Check out** a branch that is behind its upstream asks whether to update it first:
  **Update and switch**, **Switch without updating**, or Cancel.
  Double-clicking a local branch's label checks it out too.
- **Merge** offers "Create a merge commit even if fast-forward is possible" (remembered per
  repository), "Squash the commits" and "No commit". After a merge, the notice
  (**Merged** *branch* **into** *branch*) offers **Push to** *remote*; a push the remote
  rejects offers Fetch, Pull and a separate Force push…. So the staging routine is: check out `staging`, merge your branch
  into it, push — three clicks from the graph.
- **Push** goes to the branch of the same name on the remote, like git's own default
  (`push.default=simple`). A branch whose upstream has another name (made with
  `git switch -c feature origin/main`, say) is pushed there only if you pick it in the Push
  dialog, which names where the push goes; the merge notice then offers no one-click push.
  A branch without an upstream gets the branch pushed to as its upstream; an existing
  upstream is never changed.
- **Pull** on a branch that has diverged from its upstream asks whether to merge or rebase.
- **Pull and push in one click** (or ⌘⇧↓ and ⌘⇧↑, Ctrl+Shift+↓/↑ on Windows and Linux, also
  in the Repository menu): the current branch's counts show in the toolbar, always in the same
  place just before the Fetch button, as on its label in the
  graph (↓9: 9 commits to pull; ↑2: 2 to push; both when it has diverged; 0, quiet, when it is level), and change when a
  fetch brings new commits. Each count is a button: ↓ pulls the branch as its menu's **Pull**
  does (asking whether to merge or rebase a diverged branch, with the same notices); ↑ pushes
  it to its upstream as **Push** does, without the dialog. A push the remote refuses (the
  branch has diverged) offers Fetch, Pull and Force push… on its notice. A branch whose
  upstream has another name gets the Push dialog instead, which names where the push goes.
  A branch with no upstream gets **Publish** in the same place: the Push dialog, as its
  menu's Push… opens it. A repository with no remote at all gets **Publish to GitHub** there
  (and from ⌘⇧↑): the Create repository dialog (see below). Nothing shows when HEAD is
  detached; while an action runs, the counts wait for it.
- **Create repository on GitHub…** makes a GitHub repository for a repository with no remote,
  through `gh` (installed and signed in, as for pull requests; gg never reads or stores a
  token). It is offered in the Pull request tab of such a repository, as **Publish to GitHub**
  in the toolbar, with ⌘⇧↑, and in the Repository menu; not once the repository has a remote
  named `origin` (the menu then says so). The dialog starts on the name: the folder's, made
  into one GitHub takes (each run of characters other than letters, digits, `.`, `-` and `_`
  becomes `-`: `my shop` gives `my-shop`), checked as you type (at most 100 characters, not
  `.` or `..`, not starting with `-` or ending in `.git`). The owner is you to begin with, or an
  organisation `gh` says you can create repositories in (one read-only `gh api graphql`
  question, asked as the dialog opens); with `gh` signed in to more than one GitHub host, the
  host too. **Private** is chosen to begin with, or **Public**; a description (one line) is
  optional; **Push** the current branch is ticked (off, saying why, for a branch with no
  commit yet or a detached HEAD: the repository is then made empty). Enter creates, Esc
  cancels; nothing is asked of GitHub or written before you press **Create repository**.
  gg then runs `gh repo create <owner>/<name> --private|--public [--description=<text>]
  --source=. --remote origin` in the repository (`gh` makes it and adds it as `origin`, by the
  protocol `gh` is set to use), then pushes the branch to `origin` with its upstream set, as
  Publish does (git's progress, and Stop). Done, a notice offers **Open on GitHub**, and the
  repository has its `origin` at once: the Pull request tab, Push and Pull, the graph's remote
  branches. What can go wrong is said in place: `gh` not installed or not signed in (as for
  pull requests, with Try again), a name GitHub has already (beside the name), an
  organisation that does not let you (beside the owner), no connection or GitHub's rate limit,
  each with nothing made. Made but the push failed (or was stopped), the dialog says the
  repository is on GitHub as `origin` and offers **Retry push**; `origin` is kept. Stopped while
  `gh` works, it says GitHub may have made it all the same, with its page to look at. Both
  commands are in the command log. It is the only way gg adds a remote.
- Actions on one repository run one at a time, in the order asked; a second waits (the
  toolbar shows what runs and how many wait). A busy indicator shows when one takes more
  than 150 ms. An action on the current branch (reset, merge, rebase, cherry-pick, revert,
  pull, continue, abort, skip) runs only on the branch it was asked for: if another branch
  was checked out meanwhile (by an action queued before it, or in a terminal), it is refused
  with a plain notice and nothing changes.
- **Stop** appears beside the busy indicator once an action has run for 5 seconds (a hook
  that hangs, say): it ends the git command and everything it started, and the action fails
  as "Stopped.". git runs without a terminal and without input, so it never waits for a
  password or a prompt there.
- Because git runs without a terminal, anything that would ask on one fails at once instead,
  even when the app was started from a terminal: commit signing with a loopback pinentry
  (`pinentry-mode loopback`), an SSH signing key whose passphrase is not in an agent, and
  hooks that read `/dev/tty`. Use an agent (gpg-agent, ssh-agent, 1Password) or a GUI
  pinentry such as pinentry-mac; credential helpers and askpass programs keep working.
- Names (branches, tags) are checked as you type and again by the core: a name git would
  refuse, one that is taken, or one starting with `-` is refused before git runs.
- Network actions (push, pull, fetch into a branch, deleting on a remote) stop after 120 s
  without output or 2 hours in all; git never waits for a password prompt in a terminal.

## Safety confirmations

These run only after a red confirmation that says what would be lost; the core refuses them
otherwise, whatever the UI sends:

| Action | Why it is confirmed |
| --- | --- |
| Force push | It replaces the remote branch's commits; the confirmation lists the commits that would be lost there. It always uses `--force-with-lease` pinned to the remote commit you were shown: if the remote moved meanwhile, it asks again. |
| Reset hard | Uncommitted changes to tracked files are discarded and cannot be got back, and an untracked file where the target commit has a file is overwritten. The confirmation lists both; other untracked files are kept. |
| Delete a branch that is not merged | Its commits would be reachable from no branch (they stay in the reflog for a while). The confirmation says when they are safe in the current branch. |
| Delete a branch on a remote | Other people's clones lose it at their next fetch. The delete is pinned to the remote commit you were shown: if someone pushed to it since your last fetch, it is refused. |
| Delete a tag on a remote | Other people's clones lose it at their next fetch. |
| Drop a stash | Its changes are gone from the stash list. |
| Discard changes | The files' uncommitted changes go, and a new file is deleted. The confirmation says which; the notice offers Undo while it shows. |
| Amend, edit, squash or move a pushed commit | The commit is already on a remote: changing it here makes the branch differ from the remote's, and others who have it see their history diverge. |
| Abort a merge, rebase, cherry-pick or revert | The changes made to resolve its conflicts are lost. |
| Skip a rebase's commit with other changes | git puts every tracked file back: those changes go too. |

Each confirmation is for what it showed: if the branch, the commit or the files it is about
changed before the action ran, it asks again with them as they are now (or, for another
branch checked out, refuses).

While git is stopped in a merge, rebase, cherry-pick or revert, actions that would start
another one, check out something else, apply a stash or save one are refused with a plain
reason; reset stays allowed (it is a way out). The same actions are refused (and their
menu items disabled, saying why) while files still have conflicts from an earlier step,
such as a stash that did not apply cleanly.

## Keyboard shortcuts

The same list is in the app: press **?** (⌘/ on macOS, F1 on Windows and Linux).

| Keys | Does |
| --- | --- |
| ⌘O | Open a repository |
| ⇧⌘O | Clone a repository: by its link, or one of yours |
| ⌘T | New tab: the + menu (a recent repository, a folder, or clone one) |
| ⌘W | Close the tab (with none open, the window) |
| Ctrl+Tab, Ctrl+Shift+Tab | Next, previous tab |
| ⌘1…⌘8, ⌘9 | A tab, the last tab |
| ⌘, | Settings |
| ⌘+, ⌘−, ⌘⇧0 | Larger text, smaller text, the usual size (also View › Zoom In, Zoom Out, Actual Size); the size is kept |
| ?, ⌘/ (F1 on Windows and Linux) | Keyboard shortcuts |
| ⌘F | Search commits (Enter, Shift+Enter: next, previous match) |
| ↑/↓, Page Up/Down, Home/End | Select commits in the graph |
| Shift+F10, Menu key | The selected commit's menu (arrow keys, Enter, Esc in it) |
| Esc | Clear the selection, close the search, a dialog, a menu or a panel |
| ⌘C | Copy the selected commit's hash (in the graph) |
| ⌘⇧F | Fetch from all remotes |
| ⌘⇧↑, ⌘⇧↓ | Push the current branch (Publish one with no upstream; Publish to GitHub with no remote); pull it |
| ⌘R | Refresh (and the pull requests) |
| ⌘P | The branch picker: switch branch, or create one |
| ⌘K | The side panel's Commit tab, its message focused |
| ⌘⇧P | The side panel's Pull request tab, for the current branch |
| ⌘0, ⌘⇧I (Ctrl+0, Ctrl+Shift+I) | The Pull requests page, across repositories; again, back from it |
| ⌘Enter | Commit what is ticked (in the commit message) |
| ⌘G, ⌘Z | Generate with AI; undo what it wrote (in the commit message, a pull request's title or description) |
| Space, ⌘A | Tick or untick a file, tick all (in the commit panel's list) |
| Enter | Show a file's changes (in a list of files) |
| [ , ] | The previous, next file of the list (while a file's changes show) |
| N, P | The next, previous hunk (while a file's changes show) |
| ⌘C, ⌘A | Copy the lines selected, select every line (in a file's changes) |
| ⌘B | Show or hide the side panel, on the tab last used (Commit, Pull request or Worktrees) |
| ⌘⇧L | Show or hide the command log |
| F6, Shift+F6 | Next region (graph or a file's changes, newest notice, side panel), the region before |
| ⌘⌥1…⌘⌥9 (Ctrl+Shift+1…9) | Make a worktree active, by its place in the side panel |

In the command log: ↑/↓, Home/End move between rows, Enter or Space opens one, C copies its
command line. On the Pull requests page: ↑/↓, Page Up/Down, Home/End select a pull request,
Enter opens it, O opens it in the browser, P pins it, Esc puts the selection away; on a pull
request's page Esc, ⌘[ or ⌘← goes back to the list and ⌘] or ⌘→ forward again; ⌘R loads the
page again.

## The `gg` command

`gg` in a terminal opens the repository you are in; `gg <path>` the one that holds `path`
(a subfolder opens its repository, a linked worktree opens as itself, and `gg -- <path>`
takes a path that starts with `-`). It returns at once. If gg is already running, the
repository opens there (or its tab comes to the front) and the window comes forward; only
one copy of the app runs. `gg --help` and `gg --version` say what they say.

To install the command, choose **gg → Install ‘gg’ Command…** on macOS or **File → Install
‘gg’ Command…** on Windows and Linux (or "Install the command…" on the welcome screen, or
**Settings → Command line**). Pick one of the offered folders: they are already on your login shell's
`PATH`, writable by you and not inside a repository (`~/.local/bin`, `/opt/homebrew/bin` and
`/usr/local/bin` first). The app writes one small script there, named `gg`, and changes
nothing else: no administrator rights, and no edits to your shell files unless you ask for
the one line described below. It never replaces a
`gg` it did not write, and the same dialog removes the one it did. If no folder is offered,
add one such as `~/.local/bin` to your `PATH` in your shell's profile and open the dialog
again.

Installing gg with Homebrew (`brew install --cask khanshaheb34/tap/gg`) sets up the command
too: the app carries the launcher at `gg.app/Contents/Resources/gg`, and Homebrew links `gg`
in its `bin` folder (`/opt/homebrew/bin` on Apple silicon, `/usr/local/bin` on Intel) to it,
then removes the link when you uninstall gg. The app shows the command as installed by
Homebrew (on the welcome screen and in **Settings → Command line**) and leaves the link
alone: it offers neither to install over it nor to remove it. A link to the launcher made
some other way counts as installed too, and is left alone the same way.

If your shell already has a `gg` (an alias such as Oh My Zsh's `gg` for `git gui
citool`, a function, or another program earlier on `PATH`), the dialog says so: that one
wins until you remove it or rename it. Past an alias or a function, `command gg` reaches
this command anyway. The dialog learns this by asking your login shell (zsh, bash or a
POSIX sh); with fish it cannot tell, so no warning is shown there: run `type gg` in fish to
check.

When that `gg` is an alias or a function and your shell is zsh or bash, gg can turn it off
for you, but only if you ask: tick **Turn off that alias for me** in the dialog (it starts
unticked), or choose the same in **Settings → Command line**, which offers it also when
Homebrew installed the command. gg then adds one line to the end of your shell's start-up
file, where it runs after whatever made the alias:

```sh
unalias gg 2>/dev/null || :  # added by gg: lets the gg command run; gg Settings > Command line takes it out
```

(`unset -f gg 2>/dev/null || :` for a function.) `|| :` keeps a start-up file that sets
`set -e` going once the alias has gone. The file is `.zshrc` in `$ZDOTDIR` as your
`.zshenv` and `.zprofile` set it (gg asks a login zsh; a `ZDOTDIR` that `.zshrc` itself
sets for later does not count), else `~/.zshrc`, made if there is none; if zsh does not
say, nothing is offered. For bash it is the file a new terminal's bash reads: on macOS,
where terminals start login shells, the first of `~/.bash_profile`, `~/.bash_login` and
`~/.profile` that exists and can be read; on Linux, where they do not, `~/.bashrc`. gg never
makes a bash start-up file: with none, nothing is offered. Only a plain file is read or
written (a FIFO or device in its place is left alone). Nothing else in the file changes: the
line is appended (through a symbolic link, to the file it leads to, which keeps its
permissions, owner and ACLs), never added twice, and follows the file's line ends; a file
that did not end with a line break gets one before the line, and that line says so. If the
file changes while gg is adding the line, nothing is written. gg then asks your shell again:
if something that runs later (a `.zlogin`, say) still makes `gg`, gg says so rather than that
it worked. It takes effect in new terminal windows.

gg takes the line out when you remove the command in gg, or when you choose **Take the line
out** in Settings (the way back when Homebrew installed the command). Only that exact line
goes, with the line break gg added before it, if any: the file is shortened in place and is
left as it was before gg touched it (a `~/.zshrc` gg made is left empty, not deleted). If
you have added lines of your own after it since, gg does not rewrite the file: it leaves it
as it is and tells you which line to delete. If the file changes while gg is taking the line
out, it is left as it is. If you have changed the line, it is yours: gg leaves it alone, says
so, and adds no other. With fish or another shell, or
when the other `gg` is a program, nothing is offered.

Two `gg` commands run within the same instant while the app is not running yet can each
start a window of their own; once the app runs, every `gg` goes to it.

On macOS the command finds the app by its identifier, wherever it is. On Linux it starts the
app from where it was when the command was installed; after moving the app, install the
command again (the command says so when it cannot find the app). On Windows the command is
`gg.cmd`, written into a folder of your own that is already on your `PATH` (such as
`%LOCALAPPDATA%\Microsoft\WindowsApps`); it too starts the app from where it was installed.

## Updates

gg looks for a newer version shortly after its first rows are on screen (so the check never
slows its start), and then about once a day while it runs. It asks GitHub for a small file
describing the latest release (`latest.json`; GitHub answers through a redirect to its file
host). The request carries nothing about your repositories; like any web request it shows your
IP address, and a user agent naming the updater. When a
newer version is there it is downloaded in the background and its signature checked against
the key built into gg; then a notice says **gg X.Y.Z is ready** with **Restart to update**.

- gg never restarts by itself. Dismiss the notice and it comes back the next time gg starts;
  **Settings → About** keeps saying it meanwhile, with its own **Restart to update**.
- Restart is refused, with the reason, while git is working in an open repository (an
  action, or a fetch you asked for): restart once it is done. Once you restart, gg starts no
  new action until it has restarted (or the install failed): "gg is restarting to update." After the restart the new
  version runs from the same place, with the repositories and tabs that were open.
- A check or download that fails says nothing in a notice: **Settings → About** says what
  happened (GitHub could not be reached, the download was not found, its signature did not
  match, …) and gg tries again an hour later. A download whose signature does not match gg's
  key is never installed.
- Only a newer version is ever offered: never the one running, an older one or a
  pre-release.
- **Settings → About → Check for updates automatically** turns the checks off (a download
  they started stops too); **Check now** looks at once, whatever the setting.
- **Settings → About → Share anonymous usage** (on by default): each
  time gg looks for updates (automatically or with **Check now**) it also sends one small
  request, `gg.shakirul.com/update/<system>/<processor>/<version>?d=…&m=…`. `d=1` marks this
  copy's first counted check of its local day, `m=1` its first of the calendar month; nothing
  else is sent (no user agent or cookie), and no identifier exists to send. The site adds the
  request to daily totals by version, system, processor and the country Cloudflare gives it
  (the two flags add to the day's and the month's active copies), keeping no record of the
  request itself and never the IP address (Cloudflare, as the host, sees it as any server
  does), and answers with nothing. The request runs beside the check and apart from it: updates come from GitHub
  alone, its answer is never read (only whether it arrived, to know the day was counted),
  redirects are not followed, it gives up after 10 seconds, and it can neither delay nor stop
  the check. gg keeps the date of its last counted check (`lastCountedCheck` in its settings
  file) to know when a day or month is new. Turned off, the next check (no restart needed)
  sends no such request.

Where gg cannot replace itself, a notice says **gg X.Y.Z is available**, why, and links the
download page (gg.shakirul.com):

- on macOS, when gg runs from its disk image, or from where it was downloaded (macOS then
  runs a temporary copy of it): drag gg to **Applications** and open it from there;
- when gg's folder (or the app itself) cannot be written to by you;
- on Linux, when gg was installed from the `.deb` package: update it with your package
  manager (only the AppImage replaces itself).

On macOS, an app installed with Homebrew updates itself like any other (it is in
**Applications**); if it cannot, the notice and **Settings → About** also say
`brew upgrade --cask gg` (when Homebrew set up the `gg` command, which is how gg knows). On Windows the
installer runs to put the new version in place (a small progress window) and starts gg again.

## Reporting a bug

**Help → Report a Bug…** (also **Settings → About → Report a bug**) opens gg's bug report form
on GitHub in your browser, with gg's version, your operating system and its version, and git's
version already filled in. Nothing is sent until you submit the form there, and you can change
or remove anything in it first. The command log (⌘⇧L) is the most useful thing to add: see
[CONTRIBUTING.md](../CONTRIBUTING.md#reporting-a-bug).

## Upgrading from a build made before the rename

The app was renamed to gg, which gives it a new identity on macOS. Your settings, recent
repositories and open tabs are copied over once, but column widths, panel sizes and each repository's
view filters start fresh, and macOS asks again before the app may read folders such as
Documents or Desktop.


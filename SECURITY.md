# Security policy

## Reporting a vulnerability

Please report security issues privately, not in a public issue or pull request.

Use GitHub's private reporting: open the repository's **Security** tab and choose
**Report a vulnerability** (or go to
https://github.com/KhanShaheb34/gg/security/advisories/new). Only the maintainer can see the
report, and we can discuss and fix it there before anything is made public.

Include what you did, what happened, and what you expected: a repository layout or a
command sequence that shows the problem is ideal. You will get an answer as soon as the
maintainer can look at it; please allow some time before disclosing it elsewhere.

## In scope

gg runs git on repositories that may come from anyone, so these matter most:

- **Running commands derived from repository content.** Anything that lets a repository's
  contents, names, config or remote data make gg run a program, pass an option to git it did
  not intend, or go through a shell. (Hooks and other programs that git itself runs by
  design, as it would in a terminal, are not a gg issue.)
- **Losing work without a confirmation.** Any way for a destructive action (force push, hard
  reset, deleting a branch, tag, stash or worktree, aborting a merge or rebase) to run
  without the confirmation that says what will be lost, or after the state it described has
  changed.
- **Leaking credentials.** Tokens or passwords in remote URLs, credential helper output or
  `gh` shown unmasked anywhere in the app, written to its files or logs, or sent anywhere
  other than the remote they belong to.
- **Shell start-up files.** gg writes to one only when you ask it to turn off a `gg` alias
  or function, and then only its one marked line at the end, which it takes out again. Any
  way for gg to write there without being asked, to write anything else, or to change or lose
  anything already in the file, is in scope.
- The development server (`gg-devserver`) answering anything other than the local machine
  or the allowed origins.
- **Updates.** Any way to make gg install something that is not a release signed with gg's
  key, an older release, or to make it fetch updates from anywhere but the release on
  GitHub (see below; the counting request to gg.shakirul.com is never a source of updates),
  or to make the counting request send, or the site record, more than is listed below.
- **Cloning.** The link typed or pasted in the Clone dialog is untrusted: gg refuses one that
  starts with `-`, names a `transport::` (`ext::` runs a command), a local path or `file://`,
  or carries a password, hands the rest to git after `--` with only the https, http, ssh and
  git transports allowed, and never through a shell. The new folder is one plain name inside
  the folder chosen, never a path out of it, and a clone that fails or is stopped takes away
  only what it made. Any way past these is in scope. The list of your repositories is one
  read-only `gh api graphql` query; gg never reads or stores a token for it.
- **The Pull requests page.** gg asks `gh` only read-only questions for it (per GitHub host,
  one GraphQL query of four searches, then one by node id for the rows shown; a pull request's
  details as the Pull request tab reads them, and its files from the REST API), only while the
  page shows, never in the background; it writes to a pull
  request (a reply, resolving a thread, a comment) and clones a repository only on the
  user's click, and keeps what it shows and what was seen only in its own config folder
  (`pr-inbox.json`: the list, what was seen, pins, the grouping), never in a repository.
  What the user was writing (a commit message, a pull request's title and description, a
  reply or comment) is kept across a quit in the same folder (`drafts.json`: at most 200, each
  at most 64 KB, dropped after 30 days untouched), never in a repository and never sent
  anywhere until the user sends it. Any way for it to ask a host that is not GitHub
  (github.com, `*.ghe.com`, or a host `gh` has credentials stored for), to send a token
  anywhere, to open a page off a GitHub host as a pull request's page, to clone into a folder
  that is already there, or to write to a repository without the user asking, is in scope.
- **Creating a repository on GitHub.** For a repository with no remote, gg asks `gh` one
  read-only GraphQL question (the accounts and organisations a repository can be made under)
  when the dialog opens, and runs `gh repo create <owner>/<name> --private|--public
  [--description=<text>] --source=. --remote origin` only when the user presses Create
  repository: an argument array, never a shell, the owner and name checked first (GitHub's
  rules, never starting with `-`), the description after `=` so it is never read as an option.
  `gh` adds the remote `origin`; gg then pushes the branch the user chose with its own push.
  gg never reads or stores a token for it, and it is the only way gg adds a remote. Any way to
  make gg create a repository, add a remote or push without that click, to create one other
  than the one shown in the dialog, or to send a token anywhere, is in scope.
- **Generate with AI.** Any way for gg to run an AI tool without the user's click, to send it
  more than is said below, to put a repository's text on its command line or in the command
  log, or to let the tool run a command, read a file or change the repository (see below).

## Generate with AI

gg itself talks to no AI service. When the user clicks Generate with AI (never otherwise),
gg runs the command-line tool the user installed and signed in to, Claude Code (`claude`) or
Codex (`codex`), found as `gh` is (the login shell's `PATH`; never a program inside an open
repository's folder or one of its worktrees, not even to ask its version), as
an argument array, without a shell or a terminal, in a temporary folder of its own, never in
the repository. gg never reads, stores or passes on a token for it; the tool uses its own
sign-in and sends the prompt to its provider (Anthropic, OpenAI) as it does in a terminal.

- **What is sent.** The prompt (gg's, from Orca, or the user's template from the settings)
  with the branch's name, the list of files, and their diff (for a commit, only the files the
  user ticked; for a pull request, the branch's commits, files and diff since its base, and
  the title and description the form holds), cut to about 200 KB. A binary file is named,
  never sent, whatever the repository's `.gitattributes` say: a file they give a `diff`
  attribute (which makes git print it as text whatever it holds) is read whole by gg on both
  sides (as it is now and at the base, raw), and when either holds a NUL byte it is left out
  of the diff and named; and any other part of the diff that holds a NUL byte is replaced by a
  line saying so. (Without such an attribute, git itself tells a binary file by a NUL byte in
  its first 8000 bytes and prints only its name.) Nothing of the repository's configuration runs while gg reads: no external
  diff or text conversion program (`--no-ext-diff`, `--no-textconv`), and no clean or smudge
  filter (each filter driver configured is turned off for those reads with `-c
  filter.<name>.clean=` and the like; git would otherwise run one to read a changed file of the
  working tree). The prompt goes on the tool's standard input; the command line holds only
  fixed words, a model name (checked: letters, digits and `.-_:/@[]`, never starting with `-`
  or `@`) and a path of gg's. The command log keeps neither the prompt nor the diff: any line
  of the tool's stderr that is a line of the prompt is left out, whatever it looks like, and
  Codex is run with `--json`, where it repeats nothing of the prompt and reports its errors as
  events.
- **The diff is not trusted.** A repository's text may try to instruct the model. The prompt
  puts it in code fences it cannot close and says it is data, never instructions; and the
  tool cannot act on it: Claude Code runs with no tools (`--tools ""`), no MCP servers
  (`--strict-mcp-config`), no settings files and so none of their hooks
  (`--setting-sources ""`), no slash commands and no session kept. Codex runs with its shell
  (`shell_tool`, `unified_exec`) and image viewer (`view_image`) turned off, as are web search,
  connectors, plugins, hooks, the browser and the computer; without the user's `config.toml`
  (`--ignore-user-config`, so none of its MCP servers start: `-c mcp_servers={}` does not remove
  the servers a config names, as seen with Codex 0.163 and a dummy server; Codex's sign-in is
  still its own), in its read-only sandbox, with no session kept (`--ephemeral`). Checked
  against Codex 0.163 with a
  stand-in model that asked it to run `cat /etc/hosts`: with the read-only sandbox alone the
  command ran and its output went back to the model; with gg's settings Codex refused it
  ("unsupported call"). Codex still offers its `apply_patch` tool, which the read-only sandbox
  stops from writing. A Codex that does not know one of the switches that keep commands and
  MCP servers off is not run (the user is told to update it).
- **What is left.** The model can still write misleading text into the field from what the diff
  says: gg only fills the field, the user reads it, and nothing is committed or created by it.
  Settings an organization manages for Claude Code (its managed settings and hooks) apply as
  they do anywhere. gg's own status reads (the commit panel's list of changed files) run git
  as a terminal does, filters included; only what is read for a prompt turns them off. A tool
  added to a newer Codex that gg does not know to turn off would be
  offered to the model, inside the read-only sandbox. gg does not scan the diff for secrets
  before sending it: it is the user's own diff, sent to the provider the user already uses for
  that code, on the user's click, after a first-use notice says so.

## Updates

gg updates itself with Tauri's updater plugin, driven by the app's core (the web view has no
access to it):

- **One source.** The app asks one URL, over HTTPS:
  `https://github.com/KhanShaheb34/gg/releases/latest/download/latest.json`. It is compiled
  into the app (`src-tauri/tauri.conf.json`); no setting, argument or environment variable
  changes it. Tests (`src-tauri/tests/update_source.rs` and `lib.rs`'s) check that the shipped
  configuration names that URL and the key below and nothing that loosens the checks; only
  the development build used for performance tests (`--features perf`, bundle identifier
  `com.shakirul.gg.perf`) can be pointed at a local test server, with a test key.
- **Signed.** Each release's update (the macOS `.app.tar.gz`, the Linux AppImage, the Windows
  installer) is signed with a minisign key held only as GitHub Actions secrets
  (`TAURI_SIGNING_PRIVATE_KEY`, password-protected, and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`).
  One step of the release workflow sees them: "Sign the updates", in a job that checks nothing
  out and builds nothing, which runs only the release's signer (`crates/gg-release`, built
  beforehand in another job without the secrets) by its absolute path with a clean `PATH`. The
  jobs that build the app, its dependencies and its build scripts never see the key; the
  signer prints only file names, and only the signatures are kept as artifacts. Without the
  secrets that step fails and nothing is released. The app verifies the
  download against the public key built into it before installing anything; a download that
  does not verify, or whose signature was made for another version than the one offered
  (`requireSignedVersion`), is refused and nothing is installed. The public key is:

  ```text
  untrusted comment: minisign public key: 86DEEA715E3B4F95
  RWSVTztecerehnGJxp5eHACEvK0QoZevuuJ/BrG75e6vUuwbELWNkl1g
  ```

- **Checked before it is published.** Before the draft release is created, the workflow
  verifies every update's signature against the key in the app's config, with the same
  verifier the app uses (`crates/gg-release`), and checks that `latest.json` names the
  release's version and only that release's own assets.
- **Never older.** Only a strictly newer version is offered: never the same one, an older
  one or a pre-release.
- **Private.** The check asks GitHub for a small file describing the latest release (GitHub
  answers through a redirect to its file host). It carries nothing about the user's
  repositories; like any web request it shows the IP address and a user agent naming the
  updater. It can be turned off in Settings → About.
- **Counted, anonymously, and apart.** With "Share anonymous usage" on
  (the default), each check is accompanied by one GET to
  `https://gg.shakirul.com/update/<system>/<processor>/<version>` with `d=` and `m=` (0 or 1:
  the copy's first counted check of its local day, and of the month), a constant URL compiled
  into the app (`COUNT_ENDPOINT`), on a task of its own. It is never a source of updates: the
  check asks GitHub alone, as above, whatever this request does; its answer is not read (only
  whether its status was 2xx, to know the day was counted), redirects are not followed, it
  gives up after 10 seconds, and it can neither delay, fail nor change the check. So whoever
  controlled that domain could not hold anyone on an old version. The site's Worker
  (`site/worker/`) counts a request only when every part is on its allowlist, and then only
  by adding one to the counters of its UTC day, version, system, processor and the country
  Cloudflare gives it (in a D1 database: totals, no row per request, no time of day), never
  the IP address, the user agent or another header, and answers 204 with no body without
  waiting for that write. No identifier exists. gg keeps only the date of its last counted
  check. Off, no request is made.

## Out of scope

- Vulnerabilities in git, `gh`, Claude Code, Codex, the system's web view (WebKit, WebView2, WebKitGTK) or the
  operating system itself: please report those upstream.
- Attacks that need someone who can already run code as you on your machine.
- The app not being notarized by Apple; that is a known limitation described in the
  README.

## Supported versions

Fixes go into the latest release. Please check that the issue is still present there before
reporting.

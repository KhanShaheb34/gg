# gg

A small, fast desktop app for the git commit graph, your worktrees and pull requests, and the
everyday actions on them.

[![Latest release](https://img.shields.io/github/v/release/KhanShaheb34/gg?label=release&color=blue)](https://github.com/KhanShaheb34/gg/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/KhanShaheb34/gg/total?label=downloads&color=blue)](https://github.com/KhanShaheb34/gg/releases)
[![Build](https://img.shields.io/github/actions/workflow/status/KhanShaheb34/gg/ci.yml?branch=main&label=build)](https://github.com/KhanShaheb34/gg/actions/workflows/ci.yml?query=branch%3Amain)
[![Platforms: macOS, Windows, Linux](https://img.shields.io/badge/platform-macOS%20%C2%B7%20Windows%20%C2%B7%20Linux-blue)](#install)
[![Licence: MIT](https://img.shields.io/badge/licence-MIT-blue)](LICENSE)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screens/graph-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="docs/screens/graph-light.png">
  <img alt="gg showing a repository's commit graph: coloured lanes on the left, branch, remote and tag labels beside each commit's subject, then date, author and short hash columns, the side panel on the right, on its Worktrees tab, the ↑1 push count in the toolbar, and the status bar along the bottom with the repository's folder" src="docs/screens/graph-light.png" width="1280">
</picture>

gg is a small, fast app around the git you already have. It opens in under a second on a
20,000-commit repository, uses no CPU while idle, and is light enough to leave open beside
your terminal all day.

## Install

**macOS** 12 or later, Apple silicon and Intel: download gg from
**[gg.shakirul.com](https://gg.shakirul.com)** and drag it to Applications, or use
[Homebrew](https://brew.sh), which also sets up the `gg` command:

```sh
brew install --cask khanshaheb34/tap/gg
```

gg is not notarized by Apple, so the first time you open a copy you downloaded yourself,
macOS says it cannot check it. Click **Open Anyway** in **System Settings → Privacy &
Security**, or run `xattr -cr /Applications/gg.app`. Homebrew installs skip this step. (If
Homebrew asks you to trust the tap first, run `brew trust khanshaheb34/tap`.)

**Windows and Linux**: an installer, an AppImage and a `.deb` are on the
[releases page](https://github.com/KhanShaheb34/gg/releases). They are built and tested on
CI, but nobody uses them day to day yet; [docs/platforms.md](docs/platforms.md) lists what was
verified and the known gaps. Reports are very welcome.

gg updates itself: it downloads a new release in the background, checks its signature, and
waits for you to click **Restart to update**. What changed is on the
[changelog](https://gg.shakirul.com/changelog).

## Open from the terminal

```sh
gg              # opens the repository you are in
gg path/to/repo
```

Homebrew installs the command for you. Otherwise choose **gg → Install ‘gg’ Command…** (File
on Windows and Linux). If your shell has a `gg` alias, such as Oh My Zsh's, see
[The `gg` command](docs/usage.md#the-gg-command).

## What it does

- **The graph.** Every branch in coloured lanes, with tags, stashes, search and filters, one
  tab per repository. Clone from a link or from your GitHub repositories.
- **Worktrees.** Every worktree of a repository in a side panel, with its changes and how it
  stands with its upstream, kept up to date. Add, delete, or make one the active one.
- **Commit.** Tick files, write the message (or generate it with your own Claude Code or
  Codex), and commit and push in one step. Diffs open in place, with syntax colours.
- **Pull requests.** Create them, follow checks and reviews, and reply and resolve, through
  [`gh`](https://cli.github.com). One page lists your pull requests across every repository.
- **Everyday git.** Check out, merge, rebase, cherry-pick, revert, reset, push and pull from a
  right-click; a branch picker on ⌘P; a banner that walks you through conflicts.
- **Safe.** A destructive action says what it will lose and is checked against what you
  were shown. Force push always uses `--force-with-lease`. gg never edits a conflicted file.

The [usage guide](docs/usage.md) covers every action, setting and shortcut.

## How it works, and privacy

gg runs your installed git, so your SSH keys, credential helpers, config and hooks work as
they do in a terminal. git runs without a terminal, so a passphrase or signing prompt needs an
agent or a graphical pinentry.

There is no account, and nothing you do in gg is tracked. The network is used for git with
your remotes, `gh` when you use pull requests, and the update check. Each update check also
sends one anonymous count (gg's version, system and processor, nothing about you or your
repositories), which you can turn off in **Settings → About**. Generate with AI sends your
diff only when you click it, through your own Claude Code or Codex account. The details are in
[the usage guide](docs/usage.md#updates) and [SECURITY.md](SECURITY.md).

## Requirements

- git 2.36 or later.
- Optional: the GitHub CLI `gh`, signed in, for pull requests.
- Optional: Claude Code or Codex, signed in, for Generate with AI.

## Build from source

```sh
pnpm install
pnpm tauri dev      # run the app with hot reload
pnpm tauri build    # this platform's bundles, into target/release/bundle/
```

Prerequisites, tests and how the code is laid out are in [CONTRIBUTING.md](CONTRIBUTING.md)
and [docs/architecture.md](docs/architecture.md). Speed is measured in
[docs/performance.md](docs/performance.md).

## Contributing and licence

Bug reports, ideas and pull requests are welcome: see [CONTRIBUTING.md](CONTRIBUTING.md), and
[SECURITY.md](SECURITY.md) for security issues. gg is [MIT](LICENSE) licensed; parts come from
other projects ([THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)).

gg is inspired by the Git Graph extension for VS Code. Generate with AI's prompts come from
[Orca](https://github.com/stablyai/orca). Built by [Shakirul](https://shakirul.com).

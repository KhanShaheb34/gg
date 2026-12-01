// Creating a GitHub repository for a repository that has no remote (the Create repository
// dialog), the parts without the core: GitHub's naming rules, said as the user types (the core
// checks again, the same way: crates/gg-core/src/publish.rs), the name offered for the folder,
// the owners offered, and whether the repository can have one made at all.

import type { HostOwners, RepoSnapshot } from "./types";

/** Most characters of a repository's name on GitHub. */
export const MAX_NAME = 100;
/** Most characters of a description gg sends. */
export const MAX_DESCRIPTION = 350;
/** The remote the new repository is added as. */
export const REMOTE = "origin";

const TAKES = "GitHub takes letters, digits, ., - and _";
const ALLOWED = /^[A-Za-z0-9._-]$/;

/**
 * Why `name` cannot be a repository's name on GitHub, in one sentence; null when it can: 1 to
 * 100 of `A-Z a-z 0-9 . - _`, not `.` or `..`, not starting with `-`, not ending in `.git`.
 */
export function checkRepoName(name: string): string | null {
  if (name === "") return "Name the repository.";
  for (const c of name) {
    if (ALLOWED.test(c)) continue;
    const what = c === " " ? "a space" : /\p{Cc}/u.test(c) ? "a control character" : `“${c}”`;
    return `A name cannot have ${what} in it: ${TAKES}.`;
  }
  if (name.length > MAX_NAME) return `A name is at most ${MAX_NAME} characters; this one is ${name.length}.`;
  if (name === "." || name === "..") return `A repository cannot be named “${name}”.`;
  if (name.startsWith("-")) return "A name cannot start with -.";
  if (name.toLowerCase().endsWith(".git")) return "A name cannot end in .git.";
  return null;
}

/**
 * The name offered for a repository in folder `folder`: what GitHub would make of it (each run
 * of characters it does not take one `-`), without `-` at the ends or a `.git` at the end, at
 * most 100 characters; empty when nothing is left that checkRepoName takes.
 */
export function suggestRepoName(folder: string): string {
  let out = "";
  for (const c of folder) {
    if (ALLOWED.test(c)) out += c;
    else if (!out.endsWith("-")) out += "-";
  }
  let name = out;
  for (;;) {
    const before = name;
    name = name.replace(/^-+|-+$/g, "");
    if (name.toLowerCase().endsWith(".git")) name = name.slice(0, -4);
    if (name === before) break;
  }
  name = name.slice(0, MAX_NAME).replace(/-+$/, "");
  return checkRepoName(name) === null ? name : "";
}

/** Why `text` cannot be a repository's description, or null: one line, at most 350 characters. */
export function checkDescription(text: string): string | null {
  if (/\p{Cc}/u.test(text)) return "A description is one line.";
  const n = [...text].length;
  if (n > MAX_DESCRIPTION) return `A description is at most ${MAX_DESCRIPTION} characters; this one is ${n}.`;
  return null;
}

/** The last part of folder path `path` (either slash). */
export function folderName(path: string): string {
  const parts = path.split(/[\\/]+/).filter((p) => p !== "");
  return parts[parts.length - 1] ?? "";
}

/** Why a repository with `snap`'s remotes cannot have one made, or undefined: it has an `origin` already. */
export function createRepoReason(snap: Pick<RepoSnapshot, "remotes">): string | undefined {
  return snap.remotes.includes(REMOTE) ? "This repository has a remote named origin already" : undefined;
}

/** The accounts of `host` a repository can be made under: the signed-in one first, then its organisations. */
export function ownersOf(host: HostOwners | undefined): string[] {
  if (!host || host.login === null) return [];
  return [host.login, ...host.orgs];
}

/** The page a new repository will have. */
export function pageOf(host: string, owner: string, name: string): string {
  return `https://${host}/${owner}/${name}`;
}

/**
 * What can be pushed once it is made: the branch checked out, and why not when it cannot (HEAD
 * detached; the branch has no commit yet).
 */
export function pushable(snap: Pick<RepoSnapshot, "head">): { branch: string | null; why: string | null } {
  const branch = snap.head.branch;
  if (branch === null) return { branch: null, why: "HEAD is detached: there is no branch to push. The repository starts empty." };
  if (snap.head.hash === null) return { branch, why: `${branch} has no commits yet: the repository starts empty. Push once you commit.` };
  return { branch, why: null };
}

/** What the owners' problem is called, in a few words. */
export const OWNERS_PROBLEM: Record<NonNullable<HostOwners["problem"]>, string> = {
  no_gh: "The GitHub CLI (gh) was not found",
  signed_out: "gh is not signed in",
  rate_limited: "GitHub’s rate limit was reached",
  offline: "GitHub could not be reached",
  failed: "Your accounts could not be read",
};

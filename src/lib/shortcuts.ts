// The app's keyboard shortcuts, as one table: what each does, the keys for it, the group it
// is listed in on the Keyboard shortcuts sheet, and (for the window's own shortcuts) how a
// key press is matched. The window's handler (App.svelte) and the sheet both read this table,
// so the sheet cannot list a key that does nothing or miss one that does. Cmd is the command
// modifier on macOS, Ctrl elsewhere. Rows without a matcher are handled where they apply (the
// graph, the commit message, a panel) and are listed here so the sheet shows them too.

export type Shortcut =
  | { kind: "open" }
  | { kind: "newTab" }
  | { kind: "clone" }
  | { kind: "close" }
  | { kind: "reopen" }
  | { kind: "cycle"; delta: 1 | -1 }
  | { kind: "jump"; index: number }
  | { kind: "search" }
  | { kind: "fetch" }
  | { kind: "push" }
  | { kind: "pull" }
  | { kind: "refresh" }
  | { kind: "regions"; delta: 1 | -1 }
  | { kind: "log" }
  | { kind: "sidePanel" }
  | { kind: "commit" }
  | { kind: "pullRequest" }
  | { kind: "inbox" }
  | { kind: "back" }
  | { kind: "forward" }
  | { kind: "branches" }
  | { kind: "settings" }
  | { kind: "help" }
  | { kind: "zoom"; delta: 1 | -1 | 0 }
  | { kind: "worktree"; index: number };

/** Every kind of shortcut the window's handler takes (a test checks each has a row). */
export const SHORTCUT_KINDS = [
  "open",
  "newTab",
  "clone",
  "close",
  "reopen",
  "cycle",
  "jump",
  "search",
  "fetch",
  "push",
  "pull",
  "refresh",
  "regions",
  "log",
  "sidePanel",
  "commit",
  "pullRequest",
  "inbox",
  "back",
  "forward",
  "branches",
  "settings",
  "help",
  "zoom",
  "worktree",
] as const satisfies readonly Shortcut["kind"][];

type Keys = Pick<KeyboardEvent, "key" | "metaKey" | "ctrlKey" | "shiftKey" | "altKey"> &
  Partial<Pick<KeyboardEvent, "isComposing" | "code">>;

/** What a matcher is told besides the keys. */
type Context = {
  /** The command modifier alone is down (Cmd on macOS, Ctrl elsewhere), with no Alt. */
  command: boolean;
  isMac: boolean;
  /** The focus is in a text field: plain keys are its own. */
  typing: boolean;
};

export type ShortcutGroup = "Repositories" | "Graph" | "Changes" | "Actions" | "Panels" | "Worktrees" | "Pull requests";
export const SHORTCUT_GROUPS: readonly ShortcutGroup[] = ["Repositories", "Graph", "Changes", "Actions", "Panels", "Worktrees", "Pull requests"];

/**
 * A row of the table. `keys`: the keys as the sheet shows them, one alternative per entry,
 * each a list of tokens: "Mod" (⌘ / Ctrl), "Shift", "Alt" (⌥ / Alt), "Ctrl" (Control on every
 * platform), or a key's name. `macKeys` replaces them on macOS where they differ. `match`:
 * the shortcut a key press triggers, for the window's own; absent for keys handled where they
 * apply (`where` says where).
 */
export type ShortcutRow = {
  group: ShortcutGroup;
  does: string;
  keys: string[][];
  macKeys?: string[][];
  where?: string;
  /** The kind of shortcut `match` gives (the window's own rows). */
  kind?: Shortcut["kind"];
  match?: (e: Keys, c: Context) => Shortcut | null;
};

const key = (e: Keys) => e.key.toLowerCase();
/** The digit of `e` (1..9), by the key's position, so Shift or Option giving another character does not matter. */
const digit = (e: Keys): number | null => {
  const m = /^Digit([1-9])$/.exec(e.code ?? "") ?? /^([1-9])$/.exec(e.key);
  return m ? Number(m[1]) : null;
};

/**
 * Whether `e` is the ` key. Layouts that have another character left of 1 (or a dead key, which
 * gives none by itself) count by the key's position; not on macOS, where WebKit gives that
 * position's name to the key beside the left Shift on ISO keyboards.
 */
const backquote = (e: Keys, isMac: boolean): boolean => e.key === "`" || (e.code === "Backquote" && (!isMac || e.key === "Dead"));

export const SHORTCUT_TABLE: readonly ShortcutRow[] = [
  // --- Repositories ---------------------------------------------------------------------
  {
    group: "Repositories",
    does: "Open a repository",
    keys: [["Mod", "O"]],
    kind: "open",
    match: (e, c) => (c.command && !e.shiftKey && key(e) === "o" ? { kind: "open" } : null),
  },
  {
    group: "Repositories",
    does: "Clone a repository: by its link, or one of yours",
    keys: [["Mod", "Shift", "O"]],
    kind: "clone",
    match: (e, c) => (c.command && e.shiftKey && key(e) === "o" ? { kind: "clone" } : null),
  },
  {
    group: "Repositories",
    does: "New tab: open a recent repository, a folder, or clone one (the tab bar's +)",
    keys: [["Mod", "T"]],
    kind: "newTab",
    match: (e, c) => (c.command && !e.shiftKey && key(e) === "t" ? { kind: "newTab" } : null),
  },
  {
    group: "Repositories",
    does: "Close the tab (the window, with none open)",
    keys: [["Mod", "W"]],
    kind: "close",
    match: (e, c) => (c.command && !e.shiftKey && key(e) === "w" ? { kind: "close" } : null),
  },
  {
    group: "Repositories",
    does: "Reopen the tab closed last",
    keys: [["Mod", "Shift", "T"]],
    kind: "reopen",
    match: (e, c) => (c.command && e.shiftKey && key(e) === "t" ? { kind: "reopen" } : null),
  },
  {
    group: "Repositories",
    does: "Next tab, previous tab",
    keys: [
      ["Ctrl", "Tab"],
      ["Ctrl", "Shift", "Tab"],
    ],
    // On every platform.
    kind: "cycle",
    match: (e) => (e.key === "Tab" && e.ctrlKey && !e.metaKey && !e.altKey ? { kind: "cycle", delta: e.shiftKey ? -1 : 1 } : null),
  },
  {
    group: "Repositories",
    does: "Go to tab 1 to 8; the last tab",
    keys: [
      ["Mod", "1…8"],
      ["Mod", "9"],
    ],
    kind: "jump",
    match: (e, c) => {
      if (!c.command || e.shiftKey || !/^[1-9]$/.test(e.key)) return null;
      return { kind: "jump", index: e.key === "9" ? -1 : Number(e.key) - 1 };
    },
  },
  {
    group: "Repositories",
    does: "Move the tab left, right (or drag it)",
    keys: [
      ["Mod", "Shift", "ArrowLeft"],
      ["Mod", "Shift", "ArrowRight"],
    ],
    where: "on a tab",
  },
  {
    group: "Repositories",
    does: "Settings",
    keys: [["Mod", ","]],
    kind: "settings",
    match: (e, c) => (c.command && !e.shiftKey && e.key === "," ? { kind: "settings" } : null),
  },
  {
    group: "Repositories",
    does: "Keyboard shortcuts (this sheet)",
    // F1 and ⌘/ also while typing, and where ? needs AltGr.
    keys: [["?"], ["F1"]],
    macKeys: [["?"], ["Mod", "/"]],
    where: "? when no text field has the focus",
    kind: "help",
    match: (e, c) => {
      const plain = !e.metaKey && !e.ctrlKey && !e.altKey;
      if (!c.typing && e.key === "?" && plain) return { kind: "help" };
      if (!c.isMac && e.key === "F1" && plain && !e.shiftKey) return { kind: "help" };
      if (c.isMac && c.command && e.key === "/") return { kind: "help" };
      return null;
    },
  },
  {
    group: "Repositories",
    does: "Larger text, smaller text, the usual size",
    keys: [["Mod", "+"], ["Mod", "-"], ["Mod", "0"]],
    where: "in the app's window; kept for next time",
    kind: "zoom",
    // = is the + key without Shift; the number pad's keys count too.
    match: (e, c) => {
      if (!c.command) return null;
      if (e.key === "+" || e.key === "=") return { kind: "zoom", delta: 1 };
      if (e.shiftKey) return null;
      if (e.key === "-") return { kind: "zoom", delta: -1 };
      if (e.key === "0") return { kind: "zoom", delta: 0 };
      return null;
    },
  },

  // --- Graph ----------------------------------------------------------------------------
  {
    group: "Graph",
    does: "Search commits",
    keys: [["Mod", "F"]],
    kind: "search",
    match: (e, c) => (c.command && !e.shiftKey && key(e) === "f" ? { kind: "search" } : null),
  },
  { group: "Graph", does: "Next match, previous match", keys: [["Enter"], ["Shift", "Enter"]], where: "in the search field" },
  { group: "Graph", does: "Select the next or previous commit", keys: [["↓"], ["↑"]], where: "in the graph" },
  { group: "Graph", does: "A page down or up", keys: [["Page Down"], ["Page Up"]], where: "in the graph" },
  { group: "Graph", does: "The first or last commit", keys: [["Home"], ["End"]], where: "in the graph" },
  { group: "Graph", does: "The selected commit's menu", keys: [["Shift", "F10"], ["Menu"]], where: "in the graph" },
  { group: "Graph", does: "Clear the selection; close the search", keys: [["Esc"]], where: "in the graph, in the search field" },

  // --- Changes (a file's diff, where the graph is) -------------------------------------
  {
    group: "Changes",
    does: "Show the file's changes",
    keys: [["Enter"]],
    where: "in a list of files: the Commit tab, a commit's files, Committed on branch, a pull request's Files changed",
  },
  { group: "Changes", does: "Previous file, next file of the list", keys: [["["], ["]"]], where: "while a file's changes show" },
  { group: "Changes", does: "Next hunk, previous hunk", keys: [["N"], ["P"]], where: "while a file's changes show" },
  { group: "Changes", does: "Copy the lines selected; select every line", keys: [["Mod", "C"], ["Mod", "A"]], where: "in the changes: their own text, no numbers or + −" },
  { group: "Changes", does: "Close the changes (back to the list they came from)", keys: [["Esc"]], where: "in the changes, or in their list" },

  // --- Actions --------------------------------------------------------------------------
  {
    group: "Actions",
    does: "Switch branch, or create one: the branch picker",
    keys: [["Mod", "P"]],
    kind: "branches",
    // Always taken (and its default prevented): never the webview's Print.
    match: (e, c) => (c.command && !e.shiftKey && key(e) === "p" ? { kind: "branches" } : null),
  },
  {
    group: "Actions",
    does: "Fetch from all remotes",
    keys: [["Mod", "Shift", "F"]],
    kind: "fetch",
    match: (e, c) => (c.command && e.shiftKey && key(e) === "f" ? { kind: "fetch" } : null),
  },
  {
    group: "Actions",
    does: "Push the current branch (Publish one with no upstream; Publish to GitHub with no remote)",
    keys: [["Mod", "Shift", "ArrowUp"]],
    kind: "push",
    // ⌘⇧↑ in a text field selects to its start: left to it.
    match: (e, c) => (c.command && e.shiftKey && e.key === "ArrowUp" && !c.typing ? { kind: "push" } : null),
  },
  {
    group: "Actions",
    does: "Pull the current branch",
    keys: [["Mod", "Shift", "ArrowDown"]],
    kind: "pull",
    match: (e, c) => (c.command && e.shiftKey && e.key === "ArrowDown" && !c.typing ? { kind: "pull" } : null),
  },
  {
    group: "Actions",
    does: "Refresh (and the pull requests)",
    keys: [["Mod", "R"]],
    kind: "refresh",
    match: (e, c) => (c.command && !e.shiftKey && key(e) === "r" ? { kind: "refresh" } : null),
  },
  {
    group: "Actions",
    does: "Commit: the side panel's Commit tab, its message focused",
    keys: [["Mod", "K"]],
    kind: "commit",
    match: (e, c) => (c.command && !e.shiftKey && key(e) === "k" ? { kind: "commit" } : null),
  },
  { group: "Actions", does: "Commit what is ticked", keys: [["Mod", "Enter"]], where: "in the commit message" },
  {
    group: "Actions",
    does: "Generate with AI: the commit message, or the pull request’s title and description; undo it",
    keys: [
      ["Mod", "G"],
      ["Mod", "Z"],
    ],
    where: "in the commit message, the pull request’s title or description",
  },
  {
    group: "Actions",
    does: "Pull request: the side panel's Pull request tab, for the current branch",
    keys: [["Mod", "Shift", "P"]],
    kind: "pullRequest",
    // Free on every platform: the branch picker is ⌘P without Shift.
    match: (e, c) => (c.command && e.shiftKey && key(e) === "p" ? { kind: "pullRequest" } : null),
  },
  { group: "Actions", does: "Tick or untick a file (its box, with the pointer); tick all", keys: [["Space"], ["Mod", "A"]], where: "in the commit panel's list" },
  { group: "Actions", does: "Confirm a dialog; cancel it", keys: [["Enter"], ["Esc"]], where: "in a dialog" },

  // --- Panels ---------------------------------------------------------------------------
  {
    group: "Panels",
    does: "Show or hide the side panel, on the tab last used",
    keys: [["Mod", "B"]],
    kind: "sidePanel",
    match: (e, c) => (c.command && !e.shiftKey && key(e) === "b" ? { kind: "sidePanel" } : null),
  },
  {
    group: "Panels",
    does: "Show or hide the command log",
    keys: [["Mod", "Shift", "L"]],
    kind: "log",
    match: (e, c) => (c.command && e.shiftKey && key(e) === "l" ? { kind: "log" } : null),
  },
  {
    group: "Panels",
    does: "Next region (graph, newest notice, side panel); the region before",
    keys: [["F6"], ["Shift", "F6"]],
    // On every platform.
    kind: "regions",
    match: (e) => (e.key === "F6" && !e.metaKey && !e.ctrlKey && !e.altKey ? { kind: "regions", delta: e.shiftKey ? -1 : 1 } : null),
  },
  { group: "Panels", does: "The side panel's next or previous tab", keys: [["→"], ["←"]], where: "in the side panel's tabs" },
  { group: "Panels", does: "Close the details, the log; from the commit panel, the worktrees", keys: [["Esc"]], where: "in that panel" },

  // --- Worktrees ------------------------------------------------------------------------
  {
    group: "Worktrees",
    does: "Make worktree 1 to 9 active, as the side panel lists them",
    // ⌘⇧3, 4 and 5 are macOS's own (screenshots): ⌘⌥ there.
    keys: [["Ctrl", "Shift", "1…9"]],
    macKeys: [["Mod", "Alt", "1…9"]],
    kind: "worktree",
    match: (e, c) => {
      const n = digit(e);
      if (n === null) return null;
      const keysDown = c.isMac
        ? e.metaKey && e.altKey && !e.ctrlKey && !e.shiftKey
        : e.ctrlKey && e.shiftKey && !e.metaKey && !e.altKey;
      return keysDown ? { kind: "worktree", index: n - 1 } : null;
    },
  },

  // --- Pull requests --------------------------------------------------------------------
  {
    group: "Pull requests",
    does: "The Pull requests page: yours, waiting for your review, mentioning you; back from it",
    // ` is left of 1, as the page's icon is left of the first tab.
    keys: [
      ["Mod", "`"],
      ["Mod", "Shift", "I"],
    ],
    kind: "inbox",
    match: (e, c) => (c.command && (e.shiftKey ? key(e) === "i" : backquote(e, c.isMac)) ? { kind: "inbox" } : null),
  },
  { group: "Pull requests", does: "Select the next or previous pull request; the first or last", keys: [["↓"], ["↑"], ["Home"], ["End"]], where: "in the list" },
  { group: "Pull requests", does: "Open the selected pull request (or fold, unfold)", keys: [["Enter"]], where: "in the list" },
  { group: "Pull requests", does: "Pin the selected pull request to the top, or unpin it", keys: [["P"]], where: "in the list" },
  { group: "Pull requests", does: "The selected pull request's menu", keys: [["Shift", "F10"], ["Menu"]], where: "in the list" },
  {
    group: "Pull requests",
    does: "Back to the list from a pull request's page (Esc too)",
    keys: [
      ["Mod", "["],
      ["Mod", "ArrowLeft"],
    ],
    kind: "back",
    // ⌘← in a text field moves its caret: left to it.
    match: (e, c) => (c.command && !e.shiftKey && (e.key === "[" || (e.key === "ArrowLeft" && !c.typing)) ? { kind: "back" } : null),
  },
  {
    group: "Pull requests",
    does: "Forward again to the pull request's page just left",
    keys: [
      ["Mod", "]"],
      ["Mod", "ArrowRight"],
    ],
    kind: "forward",
    match: (e, c) => (c.command && !e.shiftKey && (e.key === "]" || (e.key === "ArrowRight" && !c.typing)) ? { kind: "forward" } : null),
  },
  { group: "Pull requests", does: "Open the selected pull request in the browser", keys: [["O"]], where: "in the list" },
  { group: "Pull requests", does: "Put the selection's highlight away", keys: [["Esc"]], where: "in the list" },
  { group: "Pull requests", does: "Load the pull requests again", keys: [["Mod", "R"]], where: "on the page" },
];

/**
 * The shortcut `e` triggers, or null. Keys that are part of an input method's composition
 * trigger nothing; `typing` (the focus is in a text field) leaves plain keys to it.
 */
export function shortcutFor(e: Keys, isMac: boolean, typing = false): Shortcut | null {
  if (e.isComposing) return null;
  const command = (isMac ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey) && !e.altKey;
  const context = { command, isMac, typing };
  for (const row of SHORTCUT_TABLE) {
    const found = row.match?.(e, context);
    if (found) return found;
  }
  return null;
}

/** Whether `shortcut` acts again while its keys are held down: tab cycling and the text size do. */
export function repeatable(shortcut: Shortcut): boolean {
  return shortcut.kind === "cycle" || shortcut.kind === "zoom";
}

/** A key token as `isMac` shows it ("⌘", "⇧", "Ctrl"…). */
export function keyName(token: string, isMac: boolean): string {
  const arrows: Record<string, string> = { ArrowLeft: "←", ArrowRight: "→", ArrowUp: "↑", ArrowDown: "↓" };
  const mac: Record<string, string> = { Mod: "⌘", Shift: "⇧", Alt: "⌥", Ctrl: "⌃", Enter: "↩", Tab: "⇥", Esc: "Esc", ...arrows };
  const other: Record<string, string> = { Mod: "Ctrl", Alt: "Alt", Ctrl: "Ctrl", ...arrows };
  return (isMac ? mac[token] : other[token]) ?? token;
}

/** The table as the sheet shows it on `isMac`: its rows by group, each with its keys. */
export function shortcutSheet(isMac: boolean): { group: ShortcutGroup; rows: { does: string; keys: string[][]; where?: string }[] }[] {
  return SHORTCUT_GROUPS.map((group) => ({
    group,
    rows: SHORTCUT_TABLE.filter((r) => r.group === group).map((r) => ({
      does: r.does,
      keys: ((isMac && r.macKeys) || r.keys).map((alt) => alt.map((t) => keyName(t, isMac))),
      where: r.where,
    })),
  }));
}

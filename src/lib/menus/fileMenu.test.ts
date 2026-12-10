import { describe, expect, it } from "vitest";
import { fileMenu } from "./fileMenu";

describe("fileMenu", () => {
  it("offers Copy path, and opening the file where it is in the active worktree", () => {
    const items = fileMenu({ path: "src/a.ts" });
    expect(items.map((i) => ("id" in i ? i.id : "-"))).toEqual(["file.copy", "-", "file.editor", "file.reveal"]);
    expect(items.every((i) => !("disabledReason" in i) || i.disabledReason === undefined)).toBe(true);
  });

  it("says why a file cannot be opened from here, still copying its path", () => {
    const items = fileMenu({ path: "gone.txt", notHere: "Deleted: it is not in the worktree" });
    const byId = Object.fromEntries(items.filter((i) => "id" in i).map((i) => [(i as { id: string }).id, i]));
    expect(byId["file.copy"]).not.toHaveProperty("disabledReason");
    expect(byId["file.editor"]).toHaveProperty("disabledReason", "Deleted: it is not in the worktree");
    expect(byId["file.reveal"]).toHaveProperty("disabledReason", "Deleted: it is not in the worktree");
  });
});

describe("fileMenu with the row's changes", () => {
  it("offers Show changes first, then the rest as before", () => {
    const items = fileMenu({ path: "src/a.ts" }, true);
    expect(items.map((i) => ("id" in i ? i.id : "-"))).toEqual(["file.diff", "-", "file.copy", "-", "file.editor", "file.reveal"]);
    const deleted = fileMenu({ path: "gone.txt", notHere: "Deleted: it is not in the worktree" }, true);
    expect(deleted[0]).not.toHaveProperty("disabledReason");
  });
});

describe("fileMenu of a file whose history can be read", () => {
  const idsOf = (items: ReturnType<typeof fileMenu>) => items.map((i) => ("id" in i ? i.id : "-"));

  it("offers History and blame beside Show changes, a deleted file's too", () => {
    expect(idsOf(fileMenu({ path: "src/a.ts" }, true, undefined, true))).toEqual([
      "file.diff",
      "file.history",
      "-",
      "file.copy",
      "-",
      "file.editor",
      "file.reveal",
    ]);
    const deleted = fileMenu({ path: "gone.txt", notHere: "Deleted: it is not in the worktree" }, false, undefined, true);
    expect(idsOf(deleted)).toEqual(["file.history", "-", "file.copy", "-", "file.editor", "file.reveal"]);
    expect(deleted[0]).not.toHaveProperty("disabledReason");
    expect(deleted[0]).toHaveProperty("label", "History and blame…");
  });
});

describe("fileMenu of a changed file not committed yet", () => {
  const idsOf = (items: ReturnType<typeof fileMenu>) => items.map((i) => ("id" in i ? i.id : "-"));
  const byId = (items: ReturnType<typeof fileMenu>, id: string) =>
    items.find((i) => "id" in i && i.id === id) as { label: string; danger?: boolean; disabledReason?: string };

  it("ends with Stash and Discard, Discard marked as dangerous", () => {
    const items = fileMenu({ path: "src/a.ts" }, true, { count: 1 });
    expect(idsOf(items)).toEqual([
      "file.diff",
      "-",
      "file.copy",
      "-",
      "file.editor",
      "file.reveal",
      "-",
      "file.stash",
      "file.discard",
    ]);
    expect(byId(items, "file.stash").label).toBe("Stash changes…");
    expect(byId(items, "file.discard").label).toBe("Discard changes…");
    expect(byId(items, "file.discard").danger).toBe(true);
    expect(byId(items, "file.stash").danger).toBeFalsy();
  });

  it("names how many files they act on when the row is one of several ticked", () => {
    const items = fileMenu({ path: "src/a.ts" }, true, { count: 3 });
    expect(byId(items, "file.stash").label).toBe("Stash the 3 ticked files…");
    expect(byId(items, "file.discard").label).toBe("Discard changes in the 3 ticked files…");
  });

  it("says why they cannot apply", () => {
    const items = fileMenu({ path: "src/a.ts" }, true, { count: 1, disabledReason: "Resolve its conflicts first" });
    expect(byId(items, "file.stash").disabledReason).toBe("Resolve its conflicts first");
    expect(byId(items, "file.discard").disabledReason).toBe("Resolve its conflicts first");
    expect(byId(items, "file.copy").disabledReason).toBeUndefined();
  });
});

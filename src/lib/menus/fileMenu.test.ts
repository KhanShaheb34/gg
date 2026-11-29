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

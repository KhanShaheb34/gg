import { describe, expect, it } from "vitest";
import {
  checkDescription,
  checkRepoName,
  createRepoReason,
  folderName,
  ownersOf,
  pushable,
  suggestRepoName,
} from "./repoCreate";

// The same cases as crates/gg-core/src/publish.rs: the dialog says what the core will refuse.
describe("checkRepoName", () => {
  it("takes what GitHub takes", () => {
    for (const ok of ["cat", "Cat-2", "my.repo", "a_b", ".github", "x", "a".repeat(100)]) expect(checkRepoName(ok)).toBeNull();
  });

  it("says why it refuses the rest", () => {
    expect(checkRepoName("")).toBe("Name the repository.");
    expect(checkRepoName("my cat")).toBe("A name cannot have a space in it: GitHub takes letters, digits, ., - and _.");
    expect(checkRepoName("cat/dog")).toContain("“/”");
    expect(checkRepoName("Kätzchen")).toContain("“ä”");
    expect(checkRepoName("a\tb")).toContain("a control character");
    expect(checkRepoName("a".repeat(101))).toBe("A name is at most 100 characters; this one is 101.");
    expect(checkRepoName(".")).toBe("A repository cannot be named “.”.");
    expect(checkRepoName("..")).toBe("A repository cannot be named “..”.");
    expect(checkRepoName("-cat")).toBe("A name cannot start with -.");
    expect(checkRepoName("cat.git")).toBe("A name cannot end in .git.");
    expect(checkRepoName("cat.GIT")).toBe("A name cannot end in .git.");
  });
});

describe("suggestRepoName", () => {
  it("makes the folder's name valid", () => {
    const cases: [string, string][] = [
      ["cat", "cat"],
      ["My Project (2)", "My-Project-2"],
      ["  spaced  out  ", "spaced-out"],
      ["Kätzchen", "K-tzchen"],
      ["cat.git", "cat"],
      ["--cat--", "cat"],
      ["cat-.git", "cat"],
      ["über", "ber"],
      ["日本", ""],
      ["..", ""],
      [".", ""],
      ["", ""],
      [".github", ".github"],
    ];
    for (const [folder, name] of cases) expect(suggestRepoName(folder), folder).toBe(name);
    expect(suggestRepoName(`${"a".repeat(99)}-x`)).toBe("a".repeat(99));
    for (const folder of ["a b c", "x.git.git", "-", "a\u0301", "repo (copy).git"]) {
      const s = suggestRepoName(folder);
      expect(s === "" || checkRepoName(s) === null, `${folder} → ${s}`).toBe(true);
    }
  });
});

describe("the rest of the form", () => {
  it("checks the description", () => {
    expect(checkDescription("")).toBeNull();
    expect(checkDescription("two\nlines")).toBe("A description is one line.");
    expect(checkDescription("é".repeat(350))).toBeNull();
    expect(checkDescription("é".repeat(351))).toBe("A description is at most 350 characters; this one is 351.");
  });

  it("names the folder", () => {
    expect(folderName("/Users/ada/code/my cat")).toBe("my cat");
    expect(folderName("/Users/ada/code/cat/")).toBe("cat");
    expect(folderName("C:\\code\\cat")).toBe("cat");
  });

  it("is refused with an origin already", () => {
    expect(createRepoReason({ remotes: [] })).toBeUndefined();
    expect(createRepoReason({ remotes: ["upstream"] })).toBeUndefined();
    expect(createRepoReason({ remotes: ["origin"] })).toBe("This repository has a remote named origin already");
  });

  it("offers the account, then its organisations", () => {
    expect(ownersOf(undefined)).toEqual([]);
    const host = { host: "github.com", login: "octo", orgs: ["acme"], problem: null, message: null, detail: null };
    expect(ownersOf(host)).toEqual(["octo", "acme"]);
    expect(ownersOf({ ...host, login: null, problem: "signed_out" })).toEqual([]);
  });

  it("pushes the branch checked out, when it has a commit", () => {
    expect(pushable({ head: { branch: "main", hash: "a".repeat(40) } })).toEqual({ branch: "main", why: null });
    expect(pushable({ head: { branch: "main", hash: null } }).why).toContain("main has no commits yet");
    expect(pushable({ head: { branch: null, hash: "a".repeat(40) } }).why).toContain("HEAD is detached");
  });
});

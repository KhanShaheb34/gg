import { describe, expect, it } from "vitest";
import { branchNameFromPaste } from "./branchPaste";

describe("branchNameFromPaste", () => {
  it("lowers the case and joins the words with dashes", () => {
    expect(branchNameFromPaste("Message posted to Zoom")).toBe("message-posted-to-zoom");
  });

  it("trims the ends and makes each run of spaces one dash", () => {
    expect(branchNameFromPaste("  Message posted to   Zoom  ")).toBe("message-posted-to-zoom");
  });

  it("counts tabs and line breaks as spaces", () => {
    expect(branchNameFromPaste("Fix\tthe\n\nlogin  page\r\n")).toBe("fix-the-login-page");
  });

  it("leaves a name that has no spaces as it is, but for its case", () => {
    expect(branchNameFromPaste("feature/login")).toBe("feature/login");
    expect(branchNameFromPaste("JIRA-123")).toBe("jira-123");
  });

  it("makes only whitespace nothing", () => {
    expect(branchNameFromPaste("   \n ")).toBe("");
    expect(branchNameFromPaste("")).toBe("");
  });
});

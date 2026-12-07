// Says which tests passed only on a retry (playwright.config.ts uses it on CI, where a failed
// test is tried once more): a retry turns a test that fails now and then green, and such a
// test is a bug in the test or in the app that nobody would otherwise hear of. Each is named
// in a warning on the run (GitHub shows it on the workflow's page) and in the job's summary.
// The run's result is left as it is.
import { appendFileSync } from "node:fs";
import { relative } from "node:path";
import type { Reporter, TestCase } from "@playwright/test/reporter";

/** A value in a workflow command's property (`file=…`), escaped as GitHub reads them. */
export function property(value: string): string {
  return value
    .replaceAll("%", "%25")
    .replaceAll("\r", "%0D")
    .replaceAll("\n", "%0A")
    .replaceAll(":", "%3A")
    .replaceAll(",", "%2C");
}

/** A workflow command's message, escaped as GitHub reads it. */
export function message(value: string): string {
  return value.replaceAll("%", "%25").replaceAll("\r", "%0D").replaceAll("\n", "%0A");
}

/** A cell of a Markdown table: no line break, no cell end. */
export function cell(value: string): string {
  return value.replaceAll("|", "\\|").replaceAll(/\s+/g, " ");
}

export default class FlakyReporter implements Reporter {
  private tests = new Set<TestCase>();

  onTestEnd(test: TestCase): void {
    this.tests.add(test);
  }

  onEnd(): void {
    const flaky = [...this.tests].filter((t) => t.outcome() === "flaky");
    if (flaky.length === 0) return;
    const rows: string[] = [];
    for (const test of flaky) {
      const file = relative(process.cwd(), test.location.file).replaceAll("\\", "/");
      const where = `${file}:${test.location.line}`;
      const project = test.parent.project()?.name ?? "";
      console.log(
        `::warning file=${property(file)},line=${test.location.line},title=${property("Flaky test")}::` +
          message(`Passed only on a retry${project ? ` (${project})` : ""}: ${test.title}`),
      );
      rows.push(`| \`${cell(where)}\` | ${cell(project)} | ${cell(test.title)} |`);
    }
    const summary = process.env.GITHUB_STEP_SUMMARY;
    if (!summary) return;
    const n = flaky.length;
    appendFileSync(
      summary,
      [
        `### ${n} flaky end-to-end ${n === 1 ? "test" : "tests"}`,
        "",
        "Passed only on a retry. Each is a test that fails now and then: worth a fix before it hides a real one.",
        "",
        "| Where | Browser | Test |",
        "| --- | --- | --- |",
        ...rows,
        "",
      ].join("\n"),
    );
  }
}

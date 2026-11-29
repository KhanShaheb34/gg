// Branch and tag labels beside a commit's subject: the subject keeps a readable width; a long
// name is cut in the middle, its end kept; the current branch and a short name like main are
// never the ones cut; past two labels the rest fold into "+k" (the current branch shown first);
// tooltips have the whole names.
import path from "node:path";
import type { Locator, Page } from "@playwright/test";
import { expect, makeRepo, openFolder, test } from "./fixtures";

const LONG = "release/2026.0.0-hotfix-for-the-thing-that-broke-checkout";
const CURRENT = "feature/JIRA-12345-rework-the-authentication-middleware";

const grid = (page: Page) => page.getByRole("grid", { name: "Commits" });
const rowOf = (page: Page, subject: string) => grid(page).locator('[role="row"]', { hasText: subject });
const notCut = (el: Locator) => el.evaluate((n) => n.scrollWidth <= n.clientWidth);
/** The subject's least width: 12em or 40% of the cell's content box, whichever is less. */
async function readable(row: Locator): Promise<number> {
  const width = await row.locator(".desc").evaluate((el) => {
    const s = getComputedStyle(el);
    return el.clientWidth - parseFloat(s.paddingLeft) - parseFloat(s.paddingRight);
  });
  return Math.min(12 * 13, width * 0.4) - 1;
}

test("long labels give way to the subject, cut in the middle; main and the current branch keep theirs; more than two fold into +k", async ({ gg }) => {
  const { page } = gg;
  const dir = makeRepo(
    "labels",
    (git, write) => {
      git("init", "-q", "-b", "main");
      write("a.txt", "a\n");
      git("add", "-A");
      git("commit", "-q", "-m", "Make the first thing that people will read in the graph");
      git("branch", LONG);
      git("switch", "-q", "-c", "topic");
      write("b.txt", "b\n");
      git("add", "-A");
      git("commit", "-q", "-m", "Rework the middleware so sessions survive a restart");
      git("tag", "v2.0.0-rc.1-with-a-long-tag-name");
      git("branch", "staging");
      git("switch", "-q", "-c", CURRENT);
    },
    path.join(gg.home, "many"),
  );
  await page.setViewportSize({ width: 900, height: 600 });
  await page.goto("/");
  page.once("dialog", (d) => d.accept(dir));
  await openFolder(page);
  await expect(grid(page).locator('[data-index="0"] .subject')).not.toBeEmpty();

  // main and a long release branch: main whole, the release branch cut in the middle with its end.
  const first = rowOf(page, "Make the first thing");
  const main = first.locator('.ref[data-ref="main"]');
  const long = first.locator(`.ref[data-ref="${LONG}"]`);
  await expect(main.locator(".name")).toHaveText("main");
  expect(await notCut(main.locator(".name"))).toBe(true);
  await expect(long.locator(".name")).toHaveText(/^release\/.+….+checkout$/);
  await expect(long).toHaveAttribute("title", new RegExp(`^Branch ${LONG.replaceAll(".", "\\.")}`));
  // The subject keeps a readable width.
  expect((await first.locator(".subject").boundingBox())!.width).toBeGreaterThanOrEqual(await readable(first));

  // The current branch, two others and a tag: the current one whole and first, the rest in +3.
  const head = rowOf(page, "Rework the middleware");
  const current = head.locator(".ref.current[data-slot]");
  await expect(current).toHaveAttribute("data-ref", CURRENT);
  await expect(current.locator(".name")).toHaveText(/^feature\/JIRA.+middleware$/);
  // Inside the cell with the subject: nothing pushed out of sight.
  const cell = (await head.locator(".desc").boundingBox())!;
  const sub = (await head.locator(".subject").boundingBox())!;
  expect(sub.x + sub.width).toBeLessThanOrEqual(cell.x + cell.width + 0.5);
  const more = head.locator('.ref[data-slot="more"]');
  await expect(more).toHaveText("+3");
  await expect(more).toHaveAttribute("title", /Branch topic/);
  await expect(more).toHaveAttribute("title", /Tag v2\.0\.0-rc\.1-with-a-long-tag-name/);
  await expect(more).toHaveAttribute("title", /Branch staging/);
  expect((await head.locator(".subject").boundingBox())!.width).toBeGreaterThanOrEqual(await readable(head));
});

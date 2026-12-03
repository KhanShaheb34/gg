// The repository the demo video is filmed in: "shop", a made-up storefront with a history that
// looks lived in (several branches and merges, tags, a remote that is a bare repository on disk)
// and, on `add-coupons`, uncommitted work whose diff colours well. Every name in it is
// invented. Its dates lead up to now, so the commit the film makes sits on top.
import { execFileSync } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import path from "node:path";

/** The address the app sees as `origin` (git sends it to a bare repository beside the clone). */
export const REMOTE = "https://github.com/acme/shop.git";
export const REPO = "acme/shop";

type Who = { name: string; email: string };
const MIRA: Who = { name: "Mira Lindqvist", email: "mira@example.com" };
const TOMAS: Who = { name: "Tomas Reyes", email: "tomas@example.com" };
const NOOR: Who = { name: "Noor Haddad", email: "noor@example.com" };

const CART_BEFORE = `// The cart: what is in it and what it costs.
import { price } from "./price";
import { tax } from "./tax";

export type Item = { name: string; cents: number; count: number };

export function totalOf(items: Item[], rate = 0.2): number {
  let total = 0;
  for (const item of items) {
    total += price(item) * item.count;
  }
  return Math.round(total * (1 + tax(rate)));
}

export function isEmpty(items: Item[]): boolean {
  return items.length === 0;
}
`;

const CART_AFTER = `// The cart: what is in it and what it costs.
import { type Coupon, discount } from "./coupon";
import { price } from "./price";
import { tax } from "./tax";

export type Item = { name: string; cents: number; count: number };

/** The cart's total in cents. A coupon comes off before tax. */
export function totalOf(items: Item[], coupon?: Coupon, rate = 0.2): number {
  let subtotal = 0;
  for (const item of items) {
    subtotal += price(item) * item.count;
  }
  const discounted = subtotal - discount(subtotal, coupon);
  // Rounded once, at the end, so a long cart never drifts by a cent.
  return Math.round(discounted * (1 + tax(rate)));
}

export function isEmpty(items: Item[]): boolean {
  return items.length === 0;
}
`;

const COUPON_BEFORE = `// A coupon: a code and what it takes off.
export type Coupon = { code: string; percent: number };

const CODE = /^[A-Z]+[0-9]{1,2}$/;

/** "SAVE10" is ten percent off; anything else is no coupon. */
export function parse(code: string): Coupon | undefined {
  if (!CODE.test(code)) return undefined;
  return { code, percent: Number(code.replace(/^[A-Z]+/, "")) };
}
`;

const COUPON_AFTER = `${COUPON_BEFORE}
/** What \`coupon\` takes off \`cents\`, never more than the whole. */
export function discount(cents: number, coupon?: Coupon): number {
  if (!coupon) return 0;
  return Math.min(cents, Math.round((cents * coupon.percent) / 100));
}
`;

const TEST_BEFORE = `import { expect, test } from "vitest";
import { totalOf } from "../src/cart";

const tea = { name: "Tea", cents: 450, count: 2 };

test("adds tax to the total", () => {
  expect(totalOf([tea])).toBe(1080);
});
`;

const TEST_AFTER = `import { expect, test } from "vitest";
import { totalOf } from "../src/cart";
import { parse } from "../src/coupon";

const tea = { name: "Tea", cents: 450, count: 2 };

test("adds tax to the total", () => {
  expect(totalOf([tea])).toBe(1080);
});

test("takes a coupon off before tax", () => {
  expect(totalOf([tea], parse("SAVE10"))).toBe(972);
});
`;

/**
 * Makes the repository in `parent/shop` (and its bare remote and a second worktree beside it)
 * and returns its folder. `env` is the isolated git environment the capture runs everything in.
 */
export function makeShop(parent: string, env: NodeJS.ProcessEnv): string {
  const dir = path.join(parent, "shop");
  mkdirSync(dir, { recursive: true });
  // Whole hours, the newest commit two hours ago: the history reads as recent whenever it is filmed.
  const HOUR = 3600;
  const end = Math.floor(Date.now() / 1000 / HOUR) * HOUR - 2 * HOUR;
  let steps: number[] = [];
  let at = 0;
  let who = MIRA;
  const git = (...args: string[]) => {
    const when = `${end - (steps[at] ?? 0) * HOUR} +0000`;
    return execFileSync("git", args, {
      cwd: dir,
      encoding: "utf8",
      stdio: ["ignore", "pipe", "pipe"],
      env: {
        ...env,
        GIT_AUTHOR_NAME: who.name,
        GIT_AUTHOR_EMAIL: who.email,
        GIT_COMMITTER_NAME: who.name,
        GIT_COMMITTER_EMAIL: who.email,
        GIT_AUTHOR_DATE: when,
        GIT_COMMITTER_DATE: when,
      },
    });
  };
  const write = (file: string, content: string) => {
    mkdirSync(path.dirname(path.join(dir, file)), { recursive: true });
    writeFileSync(path.join(dir, file), content);
  };

  // The script below, run twice: once to count its commits (so the dates can be laid out
  // backwards from now), once for real.
  type Step = { run: () => void; commit: boolean };
  const plan: Step[] = [];
  let n = 0;
  const commit = (subject: string, by: Who, files?: Record<string, string>) =>
    plan.push({
      commit: true,
      run() {
        who = by;
        for (const [file, content] of Object.entries(files ?? { [`notes/${++n}.md`]: `${subject}\n` })) write(file, content);
        git("add", "-A");
        git("commit", "-q", "-m", subject);
      },
    });
  const merge = (branch: string, by: Who) =>
    plan.push({
      commit: true,
      run() {
        who = by;
        git("merge", "-q", "--no-ff", "-m", `Merge branch '${branch}'`, branch);
      },
    });
  const run = (...args: string[]) => plan.push({ commit: false, run: () => void git(...args) });

  run("init", "-q", "-b", "main");
  run("config", "user.name", MIRA.name);
  run("config", "user.email", MIRA.email);
  commit("Start the shop", MIRA, {
    "README.md": "# Shop\n\nA small shop.\n",
    "package.json": '{\n  "name": "shop",\n  "version": "1.8.0",\n  "private": true\n}\n',
    "src/cart.ts": CART_BEFORE.replace("(1 + tax(rate))", "(1 + rate)").replace('import { tax } from "./tax";\n', ""),
    "src/price.ts": "import type { Item } from \"./cart\";\n\nexport const price = (item: Item) => item.cents;\n",
    "tests/cart.test.ts": TEST_BEFORE,
  });
  commit("Price items in cents", MIRA);
  commit("Add the product list", TOMAS);
  commit("Set up CI", NOOR);
  run("tag", "v1.8.0");
  run("switch", "-q", "-c", "feature/search");
  commit("Index product names", TOMAS);
  commit("Tokenise search queries", TOMAS);
  run("switch", "-q", "main");
  commit("Fix the total of an empty cart", MIRA);
  commit("Bump dependencies", NOOR);
  run("switch", "-q", "feature/search");
  commit("Rank exact matches first", TOMAS);
  commit("Highlight matches in results", TOMAS);
  run("switch", "-q", "main");
  merge("feature/search", TOMAS);
  run("tag", "v1.9.0");
  run("switch", "-q", "-c", "feature/checkout");
  commit("Add the checkout form", NOOR);
  commit("Validate the postcode", NOOR);
  run("switch", "-q", "main");
  commit("Cache product images", TOMAS);
  run("switch", "-q", "-c", "fix/cart-rounding");
  commit("Round tax once, at the end", MIRA, { "src/tax.ts": "export const tax = (rate: number) => rate;\n", "src/cart.ts": CART_BEFORE });
  commit("Test rounding on long carts", MIRA);
  run("switch", "-q", "feature/checkout");
  commit("Save the delivery address", NOOR);
  run("switch", "-q", "main");
  merge("fix/cart-rounding", MIRA);
  run("switch", "-q", "feature/checkout");
  commit("Pay with a saved card", NOOR);
  commit("Show delivery estimates", NOOR);
  run("switch", "-q", "main");
  commit("Lazy-load the product list", TOMAS);
  merge("feature/checkout", NOOR);
  run("switch", "-q", "-c", "release/2.0");
  commit("Release notes for 2.0", MIRA);
  commit("Bump version to 2.0.0", MIRA);
  run("switch", "-q", "main");
  merge("release/2.0", MIRA);
  run("tag", "v2.0.0");
  run("switch", "-q", "-c", "wishlist");
  commit("Add the wishlist model", TOMAS);
  commit("Add to wishlist from a product", TOMAS);
  run("switch", "-q", "main");
  commit("Fix a flaky checkout test", NOOR);
  commit("Update the licence year", MIRA);
  run("switch", "-q", "-c", "add-coupons");
  commit("Add the coupon model", MIRA, { "src/coupon.ts": "// A coupon: a code and what it takes off.\nexport type Coupon = { code: string; percent: number };\n" });
  run("switch", "-q", "wishlist");
  commit("Sync wishlists across devices", TOMAS);
  run("switch", "-q", "main");
  commit("Faster product search", TOMAS);
  run("switch", "-q", "-c", "hotfix");
  commit("Handle an empty search", NOOR);
  run("switch", "-q", "add-coupons");
  commit("Parse coupon codes", MIRA, { "src/coupon.ts": COUPON_BEFORE });
  run("switch", "-q", "wishlist");
  commit("Share a wishlist by link", TOMAS);
  run("switch", "-q", "add-coupons");

  // Dates: each commit one to seven hours after the one before, the same every run.
  const count = plan.filter((s) => s.commit).length;
  const gaps = Array.from({ length: count }, (_, i) => 1 + ((i * 5 + 3) % 7));
  const after: number[] = [];
  for (let i = count - 1, sum = 0; i >= 0; i--) {
    after[i] = sum;
    sum += gaps[i];
  }
  let done = 0;
  for (const step of plan) {
    steps = after;
    at = Math.min(done, count - 1);
    step.run();
    if (step.commit) done++;
  }
  at = count - 1;
  who = MIRA;

  // The remote: github.com for the app, a bare repository on disk for git. The others' branches
  // live there only; `add-coupons` is pushed and has its upstream.
  const bare = path.join(parent, "shop-origin.git");
  git("init", "-q", "--bare", "-b", "main", bare);
  git("remote", "add", "origin", REMOTE);
  git("config", `url.${bare}.insteadOf`, REMOTE);
  git("push", "-q", "-u", "origin", "main", "add-coupons", "wishlist", "hotfix");
  git("push", "-q", "origin", "--tags");
  git("remote", "set-head", "origin", "main");
  git("branch", "-q", "-D", "wishlist", "feature/search", "feature/checkout", "fix/cart-rounding", "release/2.0");
  // A second worktree, on the fix, with a change of its own.
  const other = path.join(parent, "shop.worktrees", "hotfix");
  git("worktree", "add", "-q", other, "hotfix");
  writeFileSync(path.join(other, "README.md"), "# Shop\n\nA small shop. Search for nothing and it says so.\n");

  // The work the film commits.
  write("src/cart.ts", CART_AFTER);
  write("src/coupon.ts", COUPON_AFTER);
  write("tests/cart.test.ts", TEST_AFTER);
  return dir;
}

import { spawnSync } from "node:child_process";
import { fileURLToPath, pathToFileURL } from "node:url";

// Reads gg's usage numbers: the counters the site's Worker keeps of gg's update checks
// (worker/check.ts) in the D1 database gg-usage, table counts (migrations/). Plain node, no
// dependencies; the database is asked through wrangler, with the login wrangler already has
// (`npx wrangler@4 login`). No API token.
//
//   CLOUDFLARE_ACCOUNT_ID=<id> node site/scripts/usage.mjs [report] [--days N] [--month YYYY-MM]
//   node site/scripts/usage.mjs [report] --sql      # print the queries, ask nothing
//   node site/scripts/usage.mjs [report] --local    # ask the local database of `wrangler dev`
//
// Reports:
//   daily      per day (UTC), the last N days (default 30, today included): checks, and
//              active copies (checks that were a copy's first of its local day)
//   monthly    per month: active copies (first checks of a month) and checks
//   versions   active copies in a month (default this one), by version
//   systems    the same, by system and processor
//   countries  the same, by country (XX: not known)
//   all        every report above (the default)
//
// The table: one row per UTC day, version, system, processor and country, with checks (every
// counted check), daily_actives (those with d=1) and monthly_actives (m=1). Days here are UTC;
// a copy's "day" is its own local day, so a day's actives are close to, not exactly, the
// copies seen that UTC day. The counters are kept until deleted.

const DATABASE = "gg-usage";
/** @typedef {"daily" | "monthly" | "versions" | "systems" | "countries"} Report */
/** @type {Report[]} */
const REPORTS = ["daily", "monthly", "versions", "systems", "countries"];
/** @param {string} a @returns {a is Report} */
const isReport = (a) => /** @type {string[]} */ (REPORTS).includes(a);
/** site/, where wrangler.jsonc names the database. */
const SITE = fileURLToPath(new URL("..", import.meta.url));

/** YYYY-MM-DD of `date`, in UTC. @param {Date} date */
const isoDay = (date) => date.toISOString().slice(0, 10);

/**
 * The SQL of each report; `today` is only for the daily report's first day.
 * @param {{ days?: number, month?: string, today?: Date }} [options]
 * @returns {Record<Report, string>}
 */
export function queries({ days = 30, month = new Date().toISOString().slice(0, 7), today = new Date() } = {}) {
  if (!Number.isInteger(days) || days < 1 || days > 3660) throw new Error(`--days is 1 to 3660, not ${days}`);
  if (!/^\d{4}-(0[1-9]|1[0-2])$/.test(month)) throw new Error(`--month is YYYY-MM, not ${month}`);
  const [y, m] = month.split("-").map(Number);
  const next = m === 12 ? `${y + 1}-01` : `${y}-${String(m + 1).padStart(2, "0")}`;
  const from = isoDay(new Date(Date.UTC(today.getUTCFullYear(), today.getUTCMonth(), today.getUTCDate() - (days - 1))));
  /** Monthly actives in the month, by `columns`. @param {string[]} columns */
  const byMonth = (columns) => `SELECT ${columns.join(", ")}, SUM(monthly_actives) AS monthly_actives
FROM counts
WHERE day >= '${month}-01' AND day < '${next}-01'
GROUP BY ${columns.join(", ")}
ORDER BY monthly_actives DESC, ${columns.join(", ")}`;
  return {
    daily: `SELECT day, SUM(checks) AS checks, SUM(daily_actives) AS daily_actives
FROM counts
WHERE day >= '${from}'
GROUP BY day
ORDER BY day`,
    monthly: `SELECT substr(day, 1, 7) AS month, SUM(monthly_actives) AS monthly_actives, SUM(checks) AS checks
FROM counts
GROUP BY month
ORDER BY month`,
    versions: byMonth(["version"]),
    systems: byMonth(["system", "processor"]),
    countries: byMonth(["country"]),
  };
}

/** @param {string[]} argv */
export function parse(argv) {
  /** @type {{ report: Report | "all", days: number, month: string | undefined, sql: boolean, local: boolean }} */
  const options = { report: "all", days: 30, month: undefined, sql: false, local: false };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === "--sql") options.sql = true;
    else if (a === "--local") options.local = true;
    else if (a === "--days" || a === "--month") {
      const value = argv[++i];
      if (value === undefined || value.startsWith("--")) throw new Error(`${a} needs a value`);
      if (a === "--days") options.days = Number(value);
      else options.month = value;
    }
    else if (a === "all" || isReport(a)) options.report = a;
    else throw new Error(`unknown argument: ${a}`);
  }
  return options;
}

/** @param {Record<string, unknown>[]} rows */
export function table(rows) {
  if (rows.length === 0) return "(no rows)";
  const keys = Object.keys(rows[0]);
  const cells = [keys, ...rows.map((r) => keys.map((k) => String(r[k] ?? "")))];
  const widths = keys.map((_, i) => Math.max(...cells.map((c) => c[i].length)));
  return cells.map((c) => c.map((v, i) => v.padEnd(widths[i])).join("  ").trimEnd()).join("\n");
}

/** `text` with anything that looks like an email address taken out (wrangler may print one). @param {string} text */
const redact = (text) => text.replace(/[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}/g, "<email>");

/**
 * Runs `statements` in one `wrangler d1 execute --json` and returns each one's rows, in order.
 * wrangler uses its own login; nothing here reads or passes a token.
 * @param {string[]} statements
 * @param {boolean} local
 * @returns {Record<string, unknown>[][]}
 */
function ask(statements, local) {
  const sql = statements.map((s) => `${s};`).join("\n");
  const result = spawnSync(
    "npx",
    ["--yes", "wrangler@4", "d1", "execute", DATABASE, local ? "--local" : "--remote", "--json", "--command", sql],
    { cwd: SITE, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"], maxBuffer: 64 * 1024 * 1024 },
  );
  if (result.error) throw new Error(`could not run wrangler: ${result.error.message}`);
  let answer;
  try {
    answer = JSON.parse(result.stdout);
  } catch {
    answer = undefined;
  }
  if (result.status !== 0 || !Array.isArray(answer)) {
    const said = redact(`${result.stdout}\n${result.stderr}`.trim()).slice(-2000);
    throw new Error(`wrangler d1 execute failed (exit ${result.status}):\n${said}`);
  }
  if (answer.length !== statements.length) throw new Error(`wrangler answered ${answer.length} results for ${statements.length} queries`);
  return answer.map((/** @type {{ results?: Record<string, unknown>[] }} */ r) => r.results ?? []);
}

async function main() {
  const options = parse(process.argv.slice(2));
  const all = queries(options);
  /** @type {Report[]} */
  const names = options.report === "all" ? REPORTS : [options.report];
  if (options.sql) {
    for (const name of names) console.log(`-- ${name}\n${all[name]};\n`);
    return;
  }
  if (!options.local) {
    const account = process.env.CLOUDFLARE_ACCOUNT_ID ?? "";
    if (!/^[0-9a-f]{32}$/.test(account)) throw new Error("set CLOUDFLARE_ACCOUNT_ID to the account's id (32 hex digits)");
  }
  const results = ask(names.map((n) => all[n]), options.local);
  names.forEach((name, i) => {
    console.log(`== ${name}`);
    console.log(table(results[i]));
    console.log();
  });
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main().catch((e) => {
    console.error(`usage: ${e.message}`);
    process.exit(1);
  });
}

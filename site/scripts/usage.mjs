import { pathToFileURL } from "node:url";

// Reads gg's usage numbers: the update checks the site's Worker counted (worker/index.ts) in
// the Workers Analytics Engine dataset gg_update_checks. Plain node, no dependencies.
//
//   node site/scripts/usage.mjs [report] [--days N] [--month YYYY-MM] [--sql]
//
// Reports:
//   daily      per day (UTC), the last N days (default 30): checks, and active copies (checks
//              that were a copy's first of its local day)
//   monthly    per month: active copies (first checks of a month) and checks
//   versions   active copies in a month (default this one), by version
//   systems    the same, by system and processor
//   countries  the same, by country (XX: not known)
//   all        every report above (the default)
//
// --sql prints the queries and asks nothing. Otherwise the queries go to Cloudflare's SQL API
// with the account in CLOUDFLARE_ACCOUNT_ID and a token in CLOUDFLARE_API_TOKEN, both from
// your environment (a token with Account Analytics: Read only is enough). The token is sent
// in the request's header and never printed or written anywhere.
//
// The columns: index1 = system; blob1 = version, blob2 = system, blob3 = processor,
// blob4 = country; double1 = 1, double2 = first check of the copy's day, double3 = first of
// its month. Each row is weighted by _sample_interval (Analytics Engine may sample when there
// are many rows). Days here are UTC; a copy's "day" is its own local day, so a day's actives
// are close to, not exactly, the copies seen that UTC day. Data is kept for three months.

const DATASET = "gg_update_checks";
const REPORTS = ["daily", "monthly", "versions", "systems", "countries"];

/** The SQL of each report. */
export function queries({ days = 30, month = new Date().toISOString().slice(0, 7) } = {}) {
  if (!Number.isInteger(days) || days < 1 || days > 92) throw new Error(`--days is 1 to 92, not ${days}`);
  if (!/^\d{4}-(0[1-9]|1[0-2])$/.test(month)) throw new Error(`--month is YYYY-MM, not ${month}`);
  const [y, m] = month.split("-").map(Number);
  const next = m === 12 ? `${y + 1}-01` : `${y}-${String(m + 1).padStart(2, "0")}`;
  const inMonth = `timestamp >= toDateTime('${month}-01 00:00:00') AND timestamp < toDateTime('${next}-01 00:00:00')`;
  /** Monthly actives in the month, by `columns` ({label: column}). */
  const byMonth = (columns) => {
    const labels = Object.keys(columns);
    return `SELECT ${labels.map((l) => `${columns[l]} AS ${l}`).join(", ")}, SUM(_sample_interval * double3) AS monthly_actives
FROM ${DATASET}
WHERE ${inMonth}
GROUP BY ${labels.join(", ")}
ORDER BY monthly_actives DESC`;
  };
  return {
    daily: `SELECT formatDateTime(timestamp, '%Y-%m-%d') AS day,
  SUM(_sample_interval) AS checks,
  SUM(_sample_interval * double2) AS daily_actives
FROM ${DATASET}
WHERE timestamp > NOW() - INTERVAL '${days}' DAY
GROUP BY day
ORDER BY day`,
    monthly: `SELECT formatDateTime(timestamp, '%Y-%m') AS month,
  SUM(_sample_interval * double3) AS monthly_actives,
  SUM(_sample_interval) AS checks
FROM ${DATASET}
GROUP BY month
ORDER BY month`,
    versions: byMonth({ version: "blob1" }),
    systems: byMonth({ system: "blob2", processor: "blob3" }),
    countries: byMonth({ country: "blob4" }),
  };
}

function parse(argv) {
  const options = { report: "all", days: 30, month: undefined, sql: false };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === "--sql") options.sql = true;
    else if (a === "--days" || a === "--month") {
      const value = argv[++i];
      if (value === undefined || value.startsWith("--")) throw new Error(`${a} needs a value`);
      if (a === "--days") options.days = Number(value);
      else options.month = value;
    }
    else if (a === "all" || REPORTS.includes(a)) options.report = a;
    else throw new Error(`unknown argument: ${a}`);
  }
  return options;
}

function table(rows) {
  if (rows.length === 0) return "(no rows)";
  const keys = Object.keys(rows[0]);
  const cells = [keys, ...rows.map((r) => keys.map((k) => String(r[k])))];
  const widths = keys.map((_, i) => Math.max(...cells.map((c) => c[i].length)));
  return cells.map((c) => c.map((v, i) => v.padEnd(widths[i])).join("  ")).join("\n");
}

async function ask(sql, account, token) {
  const response = await fetch(`https://api.cloudflare.com/client/v4/accounts/${account}/analytics_engine/sql`, {
    method: "POST",
    headers: { Authorization: `Bearer ${token}` },
    body: `${sql}\nFORMAT JSON`,
  });
  const text = await response.text();
  if (!response.ok) throw new Error(`the SQL API answered ${response.status}: ${text.slice(0, 500)}`);
  return JSON.parse(text).data ?? [];
}

async function main() {
  const options = parse(process.argv.slice(2));
  const all = queries(options);
  const names = options.report === "all" ? REPORTS : [options.report];
  if (options.sql) {
    for (const name of names) console.log(`-- ${name}\n${all[name]};\n`);
    return;
  }
  const account = process.env.CLOUDFLARE_ACCOUNT_ID ?? "";
  const token = process.env.CLOUDFLARE_API_TOKEN ?? "";
  if (!/^[0-9a-f]{32}$/.test(account)) throw new Error("set CLOUDFLARE_ACCOUNT_ID to the account's id (32 hex digits)");
  if (token === "") throw new Error("set CLOUDFLARE_API_TOKEN to a token with Account Analytics: Read");
  for (const name of names) {
    console.log(`== ${name}`);
    console.log(table(await ask(all[name], account, token)));
    console.log();
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main().catch((e) => {
    console.error(`usage: ${e.message}`);
    process.exit(1);
  });
}

// What a counted update check is, read from its path and query, and how it is counted: one
// added to the counters of its day in D1. Kept apart from index.ts, whose module may export
// its handler only (the Workers runtime refuses any other export).

/** The Tauri updater's names for systems and processors, which gg sends. */
const SYSTEMS = new Set(["darwin", "linux", "windows"]);
const PROCESSORS = new Set(["x86_64", "aarch64", "i686", "armv7", "riscv64"]);
/** A release's version: X.Y.Z, each part at most four digits, perhaps a pre-release. */
const VERSION = /^(0|[1-9]\d{0,3})\.(0|[1-9]\d{0,3})\.(0|[1-9]\d{0,3})(-[0-9A-Za-z]{1,12}(\.[0-9A-Za-z]{1,12}){0,3})?$/;
/** An ISO 3166-1 alpha-2 code as Cloudflare gives it (`T1` for Tor); anything else is `XX`. */
const COUNTRY = /^[A-Z][A-Z0-9]$/;

/** One counted check. */
export type Check = {
  version: string;
  system: string;
  processor: string;
  country: string;
  /** The copy's first counted check of its local day. */
  day: boolean;
  /** Its first of the calendar month. */
  month: boolean;
};

/** The part of a D1 database binding used here. */
export type Database = {
  prepare(sql: string): { bind(...values: unknown[]): { run(): Promise<unknown> } };
};

/**
 * The check `url` is, by its path and query alone, with `country` from Cloudflare's edge;
 * null when any part is not one gg sends.
 */
export function readCheck(url: URL, country: unknown): Check | null {
  const parts = url.pathname.split("/");
  if (parts.length !== 5 || parts[0] !== "" || parts[1] !== "update") return null;
  const [, , system, processor, version] = parts;
  if (!SYSTEMS.has(system) || !PROCESSORS.has(processor) || !VERSION.test(version)) return null;
  // Exactly d and m, once each, each 0 or 1; the month's first check is its day's first.
  const keys = [...url.searchParams.keys()].sort();
  if (keys.length !== 2 || keys[0] !== "d" || keys[1] !== "m") return null;
  const d = url.searchParams.get("d");
  const m = url.searchParams.get("m");
  if ((d !== "0" && d !== "1") || (m !== "0" && m !== "1") || (m === "1" && d !== "1")) return null;
  return {
    version,
    system,
    processor,
    country: typeof country === "string" && COUNTRY.test(country) ? country : "XX",
    day: d === "1",
    month: m === "1",
  };
}

/** The one statement: make the check's row, or add to it. */
export const COUNT = `INSERT INTO counts (day, version, system, processor, country, checks, daily_actives, monthly_actives)
VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6, ?7)
ON CONFLICT (day, version, system, processor, country) DO UPDATE SET
  checks = checks + 1,
  daily_actives = daily_actives + excluded.daily_actives,
  monthly_actives = monthly_actives + excluded.monthly_actives`;;

/**
 * Adds a check to the counters of its row (migrations/0001_counts.sql): the UTC day of `now`,
 * version, system, processor and country; `checks` by one, `daily_actives` and
 * `monthly_actives` by its two flags. The row is made by the first check that needs it. One
 * statement, one row written; nothing per request is kept.
 */
export async function count(db: Database, check: Check, now: Date): Promise<void> {
  await db
    .prepare(COUNT)
    .bind(
      now.toISOString().slice(0, 10),
      check.version,
      check.system,
      check.processor,
      check.country,
      check.day ? 1 : 0,
      check.month ? 1 : 0,
    )
    .run();
}

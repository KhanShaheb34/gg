// What a counted update check is, read from its path and query, and the data point it is
// written as. Kept apart from index.ts, whose module may export its handler only (the Workers
// runtime refuses any other export).

/** The update file every check is sent on to: the same one gg asks when it is not counted. */
export const LATEST = "https://github.com/KhanShaheb34/gg/releases/latest/download/latest.json";

/** What the Tauri updater puts for `{{target}}` and `{{arch}}`. */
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

/** The one call of Workers Analytics Engine used here. */
export type Dataset = {
  writeDataPoint(point: DataPoint): void;
};

export type DataPoint = { indexes: string[]; blobs: string[]; doubles: number[] };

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

/**
 * The data point a check is written as:
 * index1 = system; blob1 = version, blob2 = system, blob3 = processor, blob4 = country;
 * double1 = 1 (a check), double2 = the day's first, double3 = the month's first.
 */
export function dataPoint(check: Check): DataPoint {
  return {
    indexes: [check.system],
    blobs: [check.version, check.system, check.processor, check.country],
    doubles: [1, check.day ? 1 : 0, check.month ? 1 : 0],
  };
}

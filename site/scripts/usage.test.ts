// usage.mjs's reports, run as SQL on an in-memory SQLite with the real migration applied and
// counters written the way the Worker writes them. No wrangler, no network.
import { describe, expect, it } from "vitest";
import { type Check, count } from "../worker/check";
import { memoryDb } from "../worker/testDb";
import { parse, queries, table } from "./usage.mjs";

type Q = Record<"daily" | "monthly" | "versions" | "systems" | "countries", string>;
const reports = (o: { days?: number; month?: string; today?: Date }): Q => queries(o);

const check = (c: Partial<Check> = {}): Check => ({
  version: "0.7.0",
  system: "darwin",
  processor: "aarch64",
  country: "BD",
  day: false,
  month: false,
  ...c,
});

async function seeded() {
  const m = memoryDb();
  const at = (iso: string) => new Date(`${iso}T12:00:00Z`);
  // November: one copy on 0.6.0, seen twice.
  await count(m.db, check({ version: "0.6.0", day: true, month: true }), at("2026-11-20"));
  await count(m.db, check({ version: "0.6.0" }), at("2026-11-20"));
  // December 1: two copies, one of them on Windows in Germany.
  await count(m.db, check({ day: true, month: true }), at("2026-12-01"));
  await count(m.db, check({ system: "windows", processor: "x86_64", country: "DE", day: true, month: true }), at("2026-12-01"));
  // December 2: the first copy again (a new day, not a new month), and once more.
  await count(m.db, check({ day: true }), at("2026-12-02"));
  await count(m.db, check(), at("2026-12-02"));
  return m;
}

describe("the reports", () => {
  it("daily: checks and daily actives per UTC day, from N-1 days before today", async () => {
    const m = await seeded();
    const q = reports({ days: 3, today: new Date("2026-12-03T05:00:00Z") });
    expect(q.daily).toContain("day >= '2026-12-01'");
    expect(m.all(q.daily)).toEqual([
      { day: "2026-12-01", checks: 2, daily_actives: 2 },
      { day: "2026-12-02", checks: 2, daily_actives: 1 },
    ]);
    expect(m.all(reports({ days: 30, today: new Date("2026-12-03T05:00:00Z") }).daily)).toHaveLength(3);
  });

  it("monthly: monthly actives and checks per month", async () => {
    const m = await seeded();
    expect(m.all(reports({}).monthly)).toEqual([
      { month: "2026-11", monthly_actives: 1, checks: 2 },
      { month: "2026-12", monthly_actives: 2, checks: 4 },
    ]);
  });

  it("versions, systems and countries: monthly actives in the month asked for", async () => {
    const m = await seeded();
    const dec = reports({ month: "2026-12" });
    expect(m.all(dec.versions)).toEqual([{ version: "0.7.0", monthly_actives: 2 }]);
    expect(m.all(dec.systems)).toEqual([
      { system: "darwin", processor: "aarch64", monthly_actives: 1 },
      { system: "windows", processor: "x86_64", monthly_actives: 1 },
    ]);
    expect(m.all(dec.countries)).toEqual([
      { country: "BD", monthly_actives: 1 },
      { country: "DE", monthly_actives: 1 },
    ]);
    expect(m.all(reports({ month: "2026-11" }).versions)).toEqual([{ version: "0.6.0", monthly_actives: 1 }]);
    expect(m.all(reports({ month: "2027-01" }).versions)).toEqual([]);
  });

  it("December's month ends at the next year's January", () => {
    expect(reports({ month: "2026-12" }).versions).toContain("day >= '2026-12-01' AND day < '2027-01-01'");
  });

  it("an empty database gives empty reports", () => {
    const m = memoryDb();
    for (const sql of Object.values(reports({}))) expect(m.all(sql)).toEqual([]);
  });

  it("refuses options it cannot put in SQL safely", () => {
    for (const days of [0, -1, 1.5, Number.NaN, 3661]) expect(() => queries({ days })).toThrow(/--days/);
    for (const month of ["2026-13", "2026-1", "26-01", "2026-01'; DROP TABLE counts; --"]) {
      expect(() => queries({ month })).toThrow(/--month/);
    }
  });
});

describe("the command line", () => {
  it("reads the report and its options", () => {
    expect(parse([])).toEqual({ report: "all", days: 30, month: undefined, sql: false, local: false });
    expect(parse(["versions", "--month", "2026-11", "--local"])).toMatchObject({ report: "versions", month: "2026-11", local: true });
    expect(parse(["daily", "--days", "7", "--sql"])).toMatchObject({ report: "daily", days: 7, sql: true });
    expect(() => parse(["--days"])).toThrow(/needs a value/);
    expect(() => parse(["--token", "x"])).toThrow(/unknown argument/);
  });

  it("prints a plain table, or (no rows)", () => {
    expect(table([])).toBe("(no rows)");
    expect(table([{ month: "2026-12", monthly_actives: 2, checks: 14 }, { month: "2027-01", monthly_actives: 120, checks: 3 }])).toBe(
      ["month    monthly_actives  checks", "2026-12  2                14", "2027-01  120              3"].join("\n"),
    );
  });
});

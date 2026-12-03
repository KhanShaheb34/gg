// For the tests only: a D1 database in memory, as far as the Worker and usage.mjs use one, on
// node's own SQLite with the real migrations applied. No network, no wrangler.
import { readdirSync, readFileSync } from "node:fs";
import { DatabaseSync } from "node:sqlite";
import type { Database } from "./check";

const MIGRATIONS = new URL("../migrations/", import.meta.url);

export type Row = {
  day: string;
  version: string;
  system: string;
  processor: string;
  country: string;
  checks: number;
  daily_actives: number;
  monthly_actives: number;
};

/** A fresh database with every migration applied, in order. */
export function memoryDb() {
  const sqlite = new DatabaseSync(":memory:");
  for (const name of readdirSync(MIGRATIONS).filter((n) => n.endsWith(".sql")).sort()) {
    sqlite.exec(readFileSync(new URL(name, MIGRATIONS), "utf8"));
  }
  /** Every value the Worker bound, statement by statement. */
  const bound: unknown[][] = [];
  const db: Database = {
    prepare(sql) {
      const statement = sqlite.prepare(sql);
      return {
        bind(...values) {
          bound.push(values);
          return { run: async () => statement.run(...(values as (string | number)[])) };
        },
      };
    },
  };
  return {
    db,
    bound,
    /** Runs `sql` as usage.mjs would, returning its rows. */
    all: (sql: string) => sqlite.prepare(sql).all() as Record<string, unknown>[],
    /** The counters table, in key order. */
    rows: () =>
      sqlite.prepare("SELECT * FROM counts ORDER BY day, version, system, processor, country").all() as unknown as Row[],
  };
}

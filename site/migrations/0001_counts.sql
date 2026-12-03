-- gg's usage numbers: counters only. Each counted update check adds one to `checks` in the
-- row of its UTC day, version, system, processor and country (worker/check.ts), and one to
-- `daily_actives` when it was the copy's first of its local day (d=1), one to
-- `monthly_actives` when it was its first of the month (m=1). There is no row per request,
-- and nothing else: no time of day, address, user agent or identifier.
--
-- Applied with `npx wrangler@4 d1 migrations apply gg-usage --remote` (from site/).
CREATE TABLE counts (
  day TEXT NOT NULL,       -- UTC, YYYY-MM-DD
  version TEXT NOT NULL,   -- X.Y.Z, perhaps with a pre-release
  system TEXT NOT NULL,    -- darwin, linux or windows
  processor TEXT NOT NULL, -- x86_64, aarch64, i686, armv7 or riscv64
  country TEXT NOT NULL,   -- ISO 3166-1 alpha-2 as Cloudflare gives it, XX when not known
  checks INTEGER NOT NULL DEFAULT 0,
  daily_actives INTEGER NOT NULL DEFAULT 0,
  monthly_actives INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (day, version, system, processor, country)
) WITHOUT ROWID;

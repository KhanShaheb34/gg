// The site's Worker: what a counting request adds to the counters (and that nothing else of
// the request is kept), what adds nothing, and that every one is answered 204 with no body,
// at once, whatever happens to the write. Run with the UI's unit tests (vitest), on an
// in-memory SQLite standing in for D1 with the real migration applied; no network.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { type Database, readCheck } from "./check";
import * as module from "./index";
import worker, { type Context, type Env } from "./index";
import { memoryDb } from "./testDb";

const ORIGIN = "https://gg.shakirul.com";

/** A request as Cloudflare's edge hands it over: what identifies a client is all there. */
function request(path: string, init: { method?: string; country?: unknown } = {}): Request {
  const r = new Request(ORIGIN + path, {
    method: init.method ?? "GET",
    headers: {
      "User-Agent": "tauri-plugin-updater/2.14.1",
      "CF-Connecting-IP": "203.0.113.7",
      "X-Forwarded-For": "203.0.113.7",
      "X-Real-IP": "203.0.113.7",
      Cookie: "session=abc123",
      Accept: "application/json",
    },
  });
  return "country" in init ? Object.assign(r, { cf: { country: init.country, city: "Dhaka", asn: 64500, latitude: "23.8" } }) : r;
}

/** A Worker environment over `db` (a fresh in-memory one by default), and its context. */
function setup(db?: Database) {
  const memory = memoryDb();
  const assets = vi.fn(async (_r: Request) => new Response("<h1>page</h1>", { status: 404 }));
  const env: Env = { ASSETS: { fetch: assets }, USAGE: db ?? memory.db };
  const waiting: Promise<unknown>[] = [];
  const ctx: Context = { waitUntil: (p) => void waiting.push(p) };
  /** Fetches `r` and lets what it left in waitUntil finish, as the runtime would. */
  async function serve(r: Request): Promise<Response> {
    const response = await worker.fetch(r, env, ctx);
    await Promise.all(waiting);
    return response;
  }
  return { env, ctx, serve, waiting, assets, ...memory };
}

/** The one answer: 204, no body, no redirect, not cached. */
async function expectNoContent(response: Response) {
  expect(response.status).toBe(204);
  expect(response.headers.get("Location")).toBeNull();
  expect(response.headers.get("Cache-Control")).toBe("no-store");
  expect(await response.text()).toBe("");
}

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date("2026-12-03T10:00:00Z"));
});
afterEach(() => {
  vi.useRealTimers();
});

describe("a counted check", () => {
  it("adds one to its row of day, version, system, processor and country, and is answered with nothing", async () => {
    const { serve, rows, assets } = setup();
    await expectNoContent(await serve(request("/update/darwin/aarch64/0.7.0?d=1&m=1", { country: "BD" })));
    await expectNoContent(await serve(request("/update/windows/x86_64/0.7.0?d=1&m=0", { country: "DE" })));
    await expectNoContent(await serve(request("/update/linux/x86_64/1.10.2-rc.1?m=0&d=0", { country: "US" })));
    const common = { day: "2026-12-03", checks: 1 };
    expect(rows()).toEqual([
      { ...common, version: "0.7.0", system: "darwin", processor: "aarch64", country: "BD", daily_actives: 1, monthly_actives: 1 },
      { ...common, version: "0.7.0", system: "windows", processor: "x86_64", country: "DE", daily_actives: 1, monthly_actives: 0 },
      { ...common, version: "1.10.2-rc.1", system: "linux", processor: "x86_64", country: "US", daily_actives: 0, monthly_actives: 0 },
    ]);
    expect(assets).not.toHaveBeenCalled();
  });

  it("adds to the same row for the same key: checks by one each, the actives by their flags", async () => {
    const { serve, rows } = setup();
    for (const q of ["d=1&m=1", "d=1&m=0", "d=0&m=0", "d=0&m=0", "d=1&m=1"]) {
      await serve(request(`/update/darwin/aarch64/0.7.0?${q}`, { country: "BD" }));
    }
    expect(rows()).toEqual([
      { day: "2026-12-03", version: "0.7.0", system: "darwin", processor: "aarch64", country: "BD", checks: 5, daily_actives: 3, monthly_actives: 2 },
    ]);
  });

  it("two checks of the same key give 2; another country, processor or version is another row", async () => {
    const { serve, rows } = setup();
    await serve(request("/update/darwin/aarch64/0.7.0?d=0&m=0", { country: "BD" }));
    await serve(request("/update/darwin/aarch64/0.7.0?d=0&m=0", { country: "BD" }));
    await serve(request("/update/darwin/aarch64/0.7.0?d=0&m=0", { country: "IN" }));
    await serve(request("/update/darwin/x86_64/0.7.0?d=0&m=0", { country: "BD" }));
    await serve(request("/update/darwin/aarch64/0.6.0?d=0&m=0", { country: "BD" }));
    expect(rows().map((r) => [r.version, r.processor, r.country, r.checks])).toEqual([
      ["0.6.0", "aarch64", "BD", 1],
      ["0.7.0", "aarch64", "BD", 2],
      ["0.7.0", "aarch64", "IN", 1],
      ["0.7.0", "x86_64", "BD", 1],
    ]);
  });

  it("counts by the UTC day: a new day starts a new row at midnight UTC", async () => {
    const { serve, rows } = setup();
    vi.setSystemTime(new Date("2026-12-31T23:59:59.999Z"));
    await serve(request("/update/darwin/aarch64/0.7.0?d=1&m=1", { country: "BD" }));
    vi.setSystemTime(new Date("2027-01-01T00:00:00Z"));
    await serve(request("/update/darwin/aarch64/0.7.0?d=1&m=1", { country: "BD" }));
    expect(rows().map((r) => [r.day, r.checks])).toEqual([
      ["2026-12-31", 1],
      ["2027-01-01", 1],
    ]);
  });

  it("keeps nothing else of the request: no address, user agent, cookie, city, network or time of day", async () => {
    const { serve, rows, bound } = setup();
    await serve(request("/update/darwin/x86_64/0.7.0?d=1&m=0", { country: "BD" }));
    expect(bound).toEqual([["2026-12-03", "0.7.0", "darwin", "x86_64", "BD", 1, 0]]);
    expect(Object.keys(rows()[0]).sort()).toEqual(
      ["checks", "country", "daily_actives", "day", "monthly_actives", "processor", "system", "version"],
    );
    const written = JSON.stringify(rows());
    for (const secret of ["203.0.113.7", "tauri-plugin-updater", "session", "abc123", "Dhaka", "64500", "23.8", "json", "10:00"]) {
      expect(written).not.toContain(secret);
    }
  });

  it("puts XX for a country Cloudflare did not give, or gave in another form", async () => {
    for (const country of [undefined, null, "", "bd", "BDX", "B", 42, "<>"]) {
      expect(readCheck(new URL(`${ORIGIN}/update/darwin/aarch64/0.7.0?d=1&m=1`), country)?.country).toBe("XX");
    }
    expect(readCheck(new URL(`${ORIGIN}/update/darwin/aarch64/0.7.0?d=1&m=1`), "T1")?.country).toBe("T1");
    const { serve, rows } = setup();
    await serve(request("/update/darwin/aarch64/0.7.0?d=0&m=0"));
    expect(rows()[0].country).toBe("XX");
  });
});

describe("anything that is not a check gg sends", () => {
  const junk = [
    "/update/",
    "/update/darwin",
    "/update/darwin/aarch64",
    "/update/darwin/aarch64/0.7.0",
    "/update/darwin/aarch64/0.7.0/?d=1&m=1",
    "/update/darwin/aarch64/0.7.0/extra?d=1&m=1",
    "/update//aarch64/0.7.0?d=1&m=1",
    "/update/macos/aarch64/0.7.0?d=1&m=1",
    "/update/Darwin/aarch64/0.7.0?d=1&m=1",
    "/update/darwin/arm64/0.7.0?d=1&m=1",
    "/update/darwin/aarch64/v0.7.0?d=1&m=1",
    "/update/darwin/aarch64/0.7?d=1&m=1",
    "/update/darwin/aarch64/0.7.0.1?d=1&m=1",
    "/update/darwin/aarch64/00.7.0?d=1&m=1",
    "/update/darwin/aarch64/12345.0.0?d=1&m=1",
    "/update/darwin/aarch64/0.7.0+build?d=1&m=1",
    "/update/darwin/aarch64/0.7.0%2Bbuild?d=1&m=1",
    "/update/darwin/aarch64/0.7.0-%3Cscript%3E?d=1&m=1",
    "/update/darwin/aarch64/0.7.0-a.b.c.d.e?d=1&m=1",
    `/update/darwin/aarch64/0.7.0-${"x".repeat(200)}?d=1&m=1`,
    "/update/darwin/aarch64/0.7.0?d=1",
    "/update/darwin/aarch64/0.7.0?m=1",
    "/update/darwin/aarch64/0.7.0?d=2&m=0",
    "/update/darwin/aarch64/0.7.0?d=true&m=0",
    "/update/darwin/aarch64/0.7.0?d=0&m=1",
    "/update/darwin/aarch64/0.7.0?d=1&m=1&id=abc",
    "/update/darwin/aarch64/0.7.0?d=1&d=1&m=1",
    "/update/darwin/aarch64/0.7.0?d=1&m=1&m=1",
    "/update/darwin/aarch64/0.7.0?d=&m=",
    "/update/darwin/aarch64/0.7.0?install=1234&d=1&m=1",
    "/update/darwin/aarch64/%2E%2E?d=1&m=1",
    "/update/darwin/aarch64/0.7.0';DROP TABLE counts;--?d=1&m=1",
  ];

  it.each(junk)("%s writes nothing, and is answered the same", async (path) => {
    const { serve, rows, bound, waiting, assets } = setup();
    await expectNoContent(await serve(request(path, { country: "BD" })));
    expect(rows()).toEqual([]);
    expect(bound).toEqual([]);
    expect(waiting).toEqual([]);
    expect(assets).not.toHaveBeenCalled();
  });

  it("a check sent with another method than GET writes nothing", async () => {
    for (const method of ["HEAD", "POST", "PUT", "DELETE", "OPTIONS"]) {
      const { serve, rows } = setup();
      await expectNoContent(await serve(request("/update/darwin/aarch64/0.7.0?d=1&m=1", { method, country: "BD" })));
      expect(rows()).toEqual([]);
    }
  });
});

describe("the answer never changes, and never waits for the write", () => {
  it("is given before the write finishes, which runs on in waitUntil", async () => {
    let finish = () => {};
    const run = vi.fn(() => new Promise<void>((resolve) => (finish = resolve)));
    const { env, ctx, waiting } = setup({ prepare: () => ({ bind: () => ({ run }) }) });
    const response = await worker.fetch(request("/update/darwin/aarch64/0.7.0?d=1&m=1", { country: "BD" }), env, ctx);
    await expectNoContent(response);
    expect(run).toHaveBeenCalledOnce();
    expect(waiting).toHaveLength(1);
    let settled = false;
    void waiting[0].then(() => (settled = true));
    await Promise.resolve();
    expect(settled).toBe(false);
    finish();
    await waiting[0];
    expect(settled).toBe(true);
  });

  it("when the write is refused (a failing database), and the failure goes nowhere", async () => {
    const failing: Database = {
      prepare: () => ({
        bind: () => ({ run: () => Promise.reject(new Error("D1_ERROR: too many requests")) }),
      }),
    };
    const { serve, waiting } = setup(failing);
    await expectNoContent(await serve(request("/update/darwin/aarch64/0.7.0?d=1&m=1", { country: "BD" })));
    expect(waiting).toHaveLength(1);
    await expect(waiting[0]).resolves.toBeUndefined();
  });

  it("when preparing the write throws", async () => {
    const throwing: Database = {
      prepare() {
        throw new Error("no such table: counts");
      },
    };
    const { serve, waiting } = setup(throwing);
    await expectNoContent(await serve(request("/update/darwin/aarch64/0.7.0?d=1&m=1", { country: "BD" })));
    await expect(Promise.all(waiting)).resolves.toBeDefined();
  });

  it("when waitUntil itself throws", async () => {
    const { env } = setup();
    const ctx: Context = {
      waitUntil() {
        throw new Error("no context");
      },
    };
    await expectNoContent(await worker.fetch(request("/update/darwin/aarch64/0.7.0?d=1&m=1", { country: "BD" }), env, ctx));
  });

  it("when the database is not bound", async () => {
    const env: Env = { ASSETS: { fetch: async () => new Response("", { status: 404 }) } };
    const waiting: Promise<unknown>[] = [];
    await expectNoContent(await worker.fetch(request("/update/darwin/aarch64/0.7.0?d=1&m=1"), env, { waitUntil: (p) => void waiting.push(p) }));
    expect(waiting).toEqual([]);
  });

  it("when the request's edge data cannot be read", async () => {
    const { serve, rows } = setup();
    const r = request("/update/darwin/aarch64/0.7.0?d=1&m=1");
    Object.defineProperty(r, "cf", {
      get() {
        throw new Error("no cf");
      },
    });
    await expectNoContent(await serve(r));
    expect(rows()).toEqual([]);
  });
});

describe("the rest of the site", () => {
  it("is the static files, untouched", async () => {
    // "/update/../x" is "/x" once the URL is read: the site's.
    for (const path of ["/no-such-page", "/update", "/updates/darwin/aarch64/0.7.0?d=1&m=1", "/latest.json", "/update/../x?d=1&m=1"]) {
      const { serve, rows, assets } = setup();
      const response = await serve(request(path, { country: "BD" }));
      expect(response.status).toBe(404);
      expect(await response.text()).toBe("<h1>page</h1>");
      expect(assets).toHaveBeenCalledOnce();
      expect(new URL(assets.mock.calls[0][0].url).pathname).toBe(new URL(ORIGIN + path).pathname);
      expect(rows()).toEqual([]);
    }
  });
});

it("the script exports its handler only (the Workers runtime refuses any other export)", () => {
  expect(Object.keys(module)).toEqual(["default"]);
});

// The site's Worker: what a counting request is written as (and that nothing else of the
// request is), what is not written, and that every one is answered 204 with no body, whatever
// happens. Run with the UI's unit tests (vitest); no network.
import { describe, expect, it, vi } from "vitest";
import { type DataPoint, readCheck } from "./check";
import * as module from "./index";
import worker, { type Env } from "./index";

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

function env(write: (p: DataPoint) => void = () => {}) {
  const points: DataPoint[] = [];
  const assets = vi.fn(async (_r: Request) => new Response("<h1>page</h1>", { status: 404 }));
  const e: Env = {
    ASSETS: { fetch: assets },
    CHECKS: {
      writeDataPoint(p) {
        write(p);
        points.push(p);
      },
    },
  };
  return { env: e, points, assets };
}

/** The one answer: 204, no body, no redirect, not cached. */
async function expectNoContent(response: Response) {
  expect(response.status).toBe(204);
  expect(response.headers.get("Location")).toBeNull();
  expect(response.headers.get("Cache-Control")).toBe("no-store");
  expect(await response.text()).toBe("");
}

describe("a counted check", () => {
  it("is written as one data point of version, system, processor, country and the two flags, and answered with nothing", async () => {
    const { env: e, points, assets } = env();
    await expectNoContent(await worker.fetch(request("/update/darwin/aarch64/0.7.0?d=1&m=1", { country: "BD" }), e));
    await expectNoContent(await worker.fetch(request("/update/windows/x86_64/0.7.0?d=1&m=0", { country: "DE" }), e));
    await expectNoContent(await worker.fetch(request("/update/linux/x86_64/1.10.2-rc.1?m=0&d=0", { country: "US" }), e));
    expect(points).toEqual([
      { indexes: ["darwin"], blobs: ["0.7.0", "darwin", "aarch64", "BD"], doubles: [1, 1, 1] },
      { indexes: ["windows"], blobs: ["0.7.0", "windows", "x86_64", "DE"], doubles: [1, 1, 0] },
      { indexes: ["linux"], blobs: ["1.10.2-rc.1", "linux", "x86_64", "US"], doubles: [1, 0, 0] },
    ]);
    expect(assets).not.toHaveBeenCalled();
  });

  it("holds nothing else of the request: no address, user agent, cookie, city or network", async () => {
    const { env: e, points } = env();
    await worker.fetch(request("/update/darwin/x86_64/0.7.0?d=1&m=0", { country: "BD" }), e);
    expect(points).toHaveLength(1);
    const written = JSON.stringify(points[0]);
    for (const secret of ["203.0.113.7", "tauri-plugin-updater", "session", "abc123", "Dhaka", "64500", "23.8", "json"]) {
      expect(written).not.toContain(secret);
    }
    expect(points[0].blobs).toHaveLength(4);
    expect(points[0].doubles).toHaveLength(3);
  });

  it("puts XX for a country Cloudflare did not give, or gave in another form", async () => {
    for (const country of [undefined, null, "", "bd", "BDX", "B", 42, "<>"]) {
      expect(readCheck(new URL(`${ORIGIN}/update/darwin/aarch64/0.7.0?d=1&m=1`), country)?.country).toBe("XX");
    }
    expect(readCheck(new URL(`${ORIGIN}/update/darwin/aarch64/0.7.0?d=1&m=1`), "T1")?.country).toBe("T1");
    const { env: e, points } = env();
    await worker.fetch(request("/update/darwin/aarch64/0.7.0?d=0&m=0"), e);
    expect(points[0].blobs[3]).toBe("XX");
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
  ];

  it.each(junk)("%s is not written, and answered the same", async (path) => {
    const { env: e, points, assets } = env();
    await expectNoContent(await worker.fetch(request(path, { country: "BD" }), e));
    expect(points).toEqual([]);
    expect(assets).not.toHaveBeenCalled();
  });

  it("a check sent with another method than GET is not written", async () => {
    for (const method of ["HEAD", "POST", "PUT", "DELETE", "OPTIONS"]) {
      const { env: e, points } = env();
      await expectNoContent(await worker.fetch(request("/update/darwin/aarch64/0.7.0?d=1&m=1", { method, country: "BD" }), e));
      expect(points).toEqual([]);
    }
  });
});

describe("the answer never changes", () => {
  it("when writing throws", async () => {
    const { env: e } = env(() => {
      throw new Error("Analytics Engine is down");
    });
    await expectNoContent(await worker.fetch(request("/update/darwin/aarch64/0.7.0?d=1&m=1", { country: "BD" }), e));
  });

  it("when the dataset is not bound", async () => {
    const e: Env = { ASSETS: { fetch: async () => new Response("", { status: 404 }) } };
    await expectNoContent(await worker.fetch(request("/update/darwin/aarch64/0.7.0?d=1&m=1"), e));
  });

  it("when the request's edge data cannot be read", async () => {
    const { env: e, points } = env();
    const r = request("/update/darwin/aarch64/0.7.0?d=1&m=1");
    Object.defineProperty(r, "cf", {
      get() {
        throw new Error("no cf");
      },
    });
    await expectNoContent(await worker.fetch(r, e));
    expect(points).toEqual([]);
  });
});

describe("the rest of the site", () => {
  it("is the static files, untouched", async () => {
    // "/update/../x" is "/x" once the URL is read: the site's.
    for (const path of ["/no-such-page", "/update", "/updates/darwin/aarch64/0.7.0?d=1&m=1", "/latest.json", "/update/../x?d=1&m=1"]) {
      const { env: e, points, assets } = env();
      const response = await worker.fetch(request(path, { country: "BD" }), e);
      expect(response.status).toBe(404);
      expect(await response.text()).toBe("<h1>page</h1>");
      expect(assets).toHaveBeenCalledOnce();
      expect(new URL(assets.mock.calls[0][0].url).pathname).toBe(new URL(ORIGIN + path).pathname);
      expect(points).toEqual([]);
    }
  });
});

it("the script exports its handler only (the Workers runtime refuses any other export)", () => {
  expect(Object.keys(module)).toEqual(["default"]);
});

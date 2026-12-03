// Byte ranges for the demo video: what a Range header asks for, and what the Worker answers.
// Run with the UI's unit tests (vitest); no network.
import { describe, expect, it, vi } from "vitest";
import worker from "./index";
import { ranged, readRange } from "./range";

const URL_ = "https://gg.shakirul.com/video/demo-dark.mp4";
const FILE = Uint8Array.from({ length: 1000 }, (_, i) => i % 251);

function assets(status = 200) {
  return {
    fetch: vi.fn(
      async (_r: Request) =>
        new Response(status === 200 ? FILE : "no", {
          status,
          headers: { "Content-Type": "video/mp4", ETag: '"abc"', "Cache-Control": "public, max-age=3600" },
        }),
    ),
  };
}

const get = (range?: string, more: Record<string, string> = {}) =>
  new Request(URL_, { headers: { ...(range === undefined ? {} : { Range: range }), ...more } });

describe("readRange", () => {
  it("reads the three forms of one range", () => {
    expect(readRange("bytes=0-99", 1000)).toEqual({ start: 0, end: 99 });
    expect(readRange("bytes=500-", 1000)).toEqual({ start: 500, end: 999 });
    expect(readRange("bytes=-100", 1000)).toEqual({ start: 900, end: 999 });
    expect(readRange(" bytes=0-1 ", 1000)).toEqual({ start: 0, end: 1 });
  });

  it("stops a range at the file's end", () => {
    expect(readRange("bytes=990-5000", 1000)).toEqual({ start: 990, end: 999 });
    expect(readRange("bytes=-5000", 1000)).toEqual({ start: 0, end: 999 });
  });

  it("has no byte for a range past the end, or of nothing", () => {
    expect(readRange("bytes=1000-", 1000)).toBe("none");
    expect(readRange("bytes=1000-1001", 1000)).toBe("none");
    expect(readRange("bytes=-0", 1000)).toBe("none");
    expect(readRange("bytes=0-", 0)).toBe("none");
  });

  it("leaves anything else to the whole file", () => {
    for (const h of ["", "bytes=-", "bytes=5-2", "bytes=0-1,5-6", "items=0-1", "bytes=a-b", "bytes=0-1;", "bytes=99999999999999999999-"]) {
      expect(readRange(h, 1000), h).toBe("whole");
    }
  });
});

describe("ranged", () => {
  it("gives the file whole without a Range header, marked as accepting ranges", async () => {
    const a = assets();
    const request = get();
    const r = await ranged(request, a);
    expect(r.status).toBe(200);
    expect(r.headers.get("Accept-Ranges")).toBe("bytes");
    expect(new Uint8Array(await r.arrayBuffer())).toEqual(FILE);
    expect(a.fetch).toHaveBeenCalledWith(request);
  });

  it("gives the part a Range header names", async () => {
    const r = await ranged(get("bytes=10-19"), assets());
    expect(r.status).toBe(206);
    expect(r.headers.get("Content-Range")).toBe("bytes 10-19/1000");
    expect(r.headers.get("Content-Length")).toBe("10");
    expect(r.headers.get("Accept-Ranges")).toBe("bytes");
    expect(r.headers.get("Content-Type")).toBe("video/mp4");
    expect(r.headers.get("ETag")).toBe('"abc"');
    expect(new Uint8Array(await r.arrayBuffer())).toEqual(FILE.slice(10, 20));
  });

  it("gives Safari's first two bytes, and the file's end", async () => {
    const first = await ranged(get("bytes=0-1"), assets());
    expect(first.status).toBe(206);
    expect(first.headers.get("Content-Range")).toBe("bytes 0-1/1000");
    expect((await first.arrayBuffer()).byteLength).toBe(2);
    const last = await ranged(get("bytes=-3"), assets());
    expect(last.headers.get("Content-Range")).toBe("bytes 997-999/1000");
    expect(new Uint8Array(await last.arrayBuffer())).toEqual(FILE.slice(997));
  });

  it("asks the static files for the whole file, with none of the request's headers", async () => {
    const a = assets();
    await ranged(get("bytes=0-1", { "If-None-Match": '"abc"', Cookie: "x=1" }), a);
    const asked = a.fetch.mock.calls[0][0];
    expect(asked.url).toBe(URL_);
    expect([...asked.headers.keys()]).toEqual([]);
  });

  it("answers 416 with the size when no byte is in the range", async () => {
    const r = await ranged(get("bytes=1000-"), assets());
    expect(r.status).toBe(416);
    expect(r.headers.get("Content-Range")).toBe("bytes */1000");
    expect(await r.text()).toBe("");
  });

  it("gives the whole file for a Range it does not serve in parts", async () => {
    const r = await ranged(get("bytes=0-1,5-6"), assets());
    expect(r.status).toBe(200);
    expect(r.headers.get("Content-Range")).toBeNull();
    expect((await r.arrayBuffer()).byteLength).toBe(1000);
  });

  it("gives the whole file when If-Range names another version, the part when it names this one", async () => {
    const other = await ranged(get("bytes=0-1", { "If-Range": '"old"' }), assets());
    expect(other.status).toBe(200);
    expect((await other.arrayBuffer()).byteLength).toBe(1000);
    const same = await ranged(get("bytes=0-1", { "If-Range": '"abc"' }), assets());
    expect(same.status).toBe(206);
  });

  it("passes on what is not a file as it is", async () => {
    const r = await ranged(get("bytes=0-1"), assets(404));
    expect(r.status).toBe(404);
    expect(r.headers.get("Content-Range")).toBeNull();
  });

  it("leaves other methods to the static files", async () => {
    const a = assets();
    const request = new Request(URL_, { method: "HEAD", headers: { Range: "bytes=0-1" } });
    await ranged(request, a);
    expect(a.fetch).toHaveBeenCalledWith(request);
  });
});

describe("the Worker", () => {
  it("serves ranges under /video/ and nowhere else", async () => {
    const a = assets();
    const video = await worker.fetch(get("bytes=0-1"), { ASSETS: a }, { waitUntil() {} });
    expect(video.status).toBe(206);
    const page = await worker.fetch(new Request("https://gg.shakirul.com/og.png", { headers: { Range: "bytes=0-1" } }), { ASSETS: a }, { waitUntil() {} });
    expect(page.status).toBe(200);
    expect(page.headers.get("Accept-Ranges")).toBeNull();
  });
});

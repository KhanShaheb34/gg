// Byte ranges for the demo video. Cloudflare's static assets answer a Range request with the
// whole file, and Safari does not play a video from a server that does so. The Worker
// therefore runs first for /video/* (wrangler.jsonc) and cuts the range out itself. Kept apart
// from index.ts, whose module may export its handler only.

/** The part of the static files' binding used here. */
export type Assets = { fetch(request: Request): Promise<Response> };

/** A single range of a file of `size` bytes, both ends included. */
export type Span = { start: number; end: number };

/**
 * What a Range header asks of a file of `size` bytes: a span; "whole" when the header is one
 * this does not serve in parts (another unit, several ranges, not well formed), which the
 * standard lets a server answer with the whole file; "none" when it is well formed and no
 * byte of the file is in it (416).
 */
export function readRange(header: string, size: number): Span | "whole" | "none" {
  const m = /^bytes=(\d*)-(\d*)$/.exec(header.trim());
  if (!m || (m[1] === "" && m[2] === "")) return "whole";
  if (m[1] === "") {
    // The last N bytes.
    const n = Number(m[2]);
    if (!Number.isSafeInteger(n)) return "whole";
    if (n === 0 || size === 0) return "none";
    return { start: Math.max(0, size - n), end: size - 1 };
  }
  const start = Number(m[1]);
  const end = m[2] === "" ? size - 1 : Number(m[2]);
  if (!Number.isSafeInteger(start) || !Number.isSafeInteger(end)) return "whole";
  if (m[2] !== "" && end < start) return "whole";
  if (start >= size) return "none";
  return { start, end: Math.min(end, size - 1) };
}

/**
 * The static file `request` asks for, in the part its Range header names. Without a Range
 * header (or for anything but GET) it is the file as the static files give it, marked as
 * accepting ranges.
 */
export async function ranged(request: Request, assets: Assets): Promise<Response> {
  const range = request.headers.get("Range");
  if (request.method !== "GET" || range === null) return acceptsRanges(await assets.fetch(request));

  // The whole file, asked for plainly: no Range, and no condition that could answer 304.
  const whole = await assets.fetch(new Request(request.url, { method: "GET" }));
  if (whole.status !== 200) return whole;
  // If-Range: the part only if the file is still the one the client has.
  const ifRange = request.headers.get("If-Range");
  if (ifRange !== null && ifRange !== whole.headers.get("ETag")) return acceptsRanges(whole);

  const bytes = await whole.arrayBuffer();
  const span = readRange(range, bytes.byteLength);
  const headers = new Headers(whole.headers);
  headers.set("Accept-Ranges", "bytes");
  headers.delete("Content-Encoding");
  if (span === "whole") {
    headers.set("Content-Length", String(bytes.byteLength));
    return new Response(bytes, { status: 200, headers });
  }
  if (span === "none") {
    headers.set("Content-Range", `bytes */${bytes.byteLength}`);
    headers.delete("Content-Length");
    return new Response(null, { status: 416, headers });
  }
  headers.set("Content-Range", `bytes ${span.start}-${span.end}/${bytes.byteLength}`);
  headers.set("Content-Length", String(span.end - span.start + 1));
  return new Response(bytes.slice(span.start, span.end + 1), { status: 206, headers });
}

function acceptsRanges(response: Response): Response {
  if (response.status !== 200) return response;
  const headers = new Headers(response.headers);
  headers.set("Accept-Ranges", "bytes");
  return new Response(response.body, { status: 200, headers });
}

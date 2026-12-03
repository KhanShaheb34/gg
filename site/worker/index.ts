// gg.shakirul.com's one Worker script. Everything on the site is still the static files in
// public/ (wrangler.jsonc runs this script first for /update/* and /video/* only); this counts gg's update
// checks.
//
// gg (with "Share anonymous usage" on, the default) sends, beside each
// update check and apart from it,
//
//   /update/<system>/<processor>/<version>?d=<0|1>&m=<0|1>
//
// d=1 on its first counted check of the local day, m=1 on its first of the month. A request
// whose every part is one gg can send adds one to the counters of its row in the D1 database
// (UTC day, version, system, processor and the country Cloudflare's edge puts the request in;
// the two flags add to the day's and month's actives); anything else adds nothing. No row is
// kept per request. Nothing else is read from the request: not the IP address, the user agent,
// a cookie or any other header. Whatever happens, the answer is the same: 204, no body, and it
// does not wait for the write (which runs after it, in waitUntil, its failures ignored). gg
// never learns anything about updates from here (it asks GitHub for those) and reads nothing
// of this answer but its status.

import { count, type Database, readCheck } from "./check";
import { ranged } from "./range";

export type Env = {
  /** The site's static files (public/). */
  ASSETS: { fetch(request: Request): Promise<Response> };
  /** The usage counters (D1); missing, nothing is written. */
  USAGE?: Database;
};

/** The part of the Workers execution context used here. */
export type Context = { waitUntil(promise: Promise<unknown>): void };

/** The answer to every counting request: nothing, never cached. */
function noContent(): Response {
  return new Response(null, { status: 204, headers: { "Cache-Control": "no-store" } });
}

export default {
  async fetch(request: Request, env: Env, ctx: Context): Promise<Response> {
    const url = new URL(request.url);
    // The demo video, in the byte ranges Safari asks for (range.ts).
    if (url.pathname.startsWith("/video/")) return ranged(request, env.ASSETS);
    // The Worker also runs for a path no file matches; those stay the site's (its 404 page).
    if (!url.pathname.startsWith("/update/")) return env.ASSETS.fetch(request);
    try {
      if (request.method === "GET" && env.USAGE) {
        const cf = (request as Request & { cf?: { country?: unknown } }).cf;
        const check = readCheck(url, cf?.country);
        if (check) ctx.waitUntil(count(env.USAGE, check, new Date()).catch(() => {}));
      }
    } catch {
      // Nothing to say: the answer is the same.
    }
    return noContent();
  },
};

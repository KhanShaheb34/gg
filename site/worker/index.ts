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
// whose every part is one gg can send is written as one data point (version, system,
// processor, the country Cloudflare's edge puts the request in, and the two flags); anything
// else is not written. Nothing else is read from the request: not the IP address, the user
// agent, a cookie or any other header. Whatever happens, the answer is the same: 204, no
// body. gg never learns anything about updates from here (it asks GitHub for those) and
// reads nothing of this answer but its status.

import { dataPoint, type Dataset, readCheck } from "./check";
import { ranged } from "./range";

export type Env = {
  /** The site's static files (public/). */
  ASSETS: { fetch(request: Request): Promise<Response> };
  /** The checks' dataset; missing, nothing is written. */
  CHECKS?: Dataset;
};

/** The answer to every counting request: nothing, never cached. */
function noContent(): Response {
  return new Response(null, { status: 204, headers: { "Cache-Control": "no-store" } });
}

export default {
  async fetch(request: Request, env: Env): Promise<Response> {
    const url = new URL(request.url);
    // The Worker also runs for a path no file matches; those stay the site's (its 404 page).
    // The demo video, in the byte ranges Safari asks for (range.ts).
    if (url.pathname.startsWith("/video/")) return ranged(request, env.ASSETS);
    if (!url.pathname.startsWith("/update/")) return env.ASSETS.fetch(request);
    try {
      if (request.method === "GET") {
        const cf = (request as Request & { cf?: { country?: unknown } }).cf;
        const check = readCheck(url, cf?.country);
        if (check) env.CHECKS?.writeDataPoint(dataPoint(check));
      }
    } catch {
      // Nothing to say: the answer is the same.
    }
    return noContent();
  },
};

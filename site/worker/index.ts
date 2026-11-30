// gg.shakirul.com's one Worker script. Everything on the site is still the static files in
// public/ (wrangler.jsonc runs this script first for /update/* only); this counts gg's update
// checks and sends each on to GitHub's latest.json.
//
// gg (with "Count this copy in anonymous usage numbers" on, the default) asks
//
//   /update/<system>/<processor>/<version>?d=<0|1>&m=<0|1>
//
// before GitHub: d=1 on its first counted check of the local day, m=1 on its first of the
// month. A check whose every part is one gg can send is written as one data point (version,
// system, processor, the country Cloudflare's edge puts the request in, and the two flags);
// anything else is not written. Nothing else is read from the request: not the IP address,
// the user agent, a cookie or any other header. Whatever happens, the answer is the same
// redirect to GitHub's file, so the signed file has one source, a release changes nothing
// here, and counting can never make a check fail (gg also falls back to GitHub by itself).

import { dataPoint, type Dataset, LATEST, readCheck } from "./check";

export type Env = {
  /** The site's static files (public/). */
  ASSETS: { fetch(request: Request): Promise<Response> };
  /** The checks' dataset; missing, nothing is written. */
  CHECKS?: Dataset;
};

/** The answer to every check: to GitHub's file, never cached. */
function toLatest(): Response {
  return new Response(null, { status: 302, headers: { Location: LATEST, "Cache-Control": "no-store" } });
}

export default {
  async fetch(request: Request, env: Env): Promise<Response> {
    const url = new URL(request.url);
    // The Worker also runs for a path no file matches; those stay the site's (its 404 page).
    if (!url.pathname.startsWith("/update/")) return env.ASSETS.fetch(request);
    try {
      if (request.method === "GET") {
        const cf = (request as Request & { cf?: { country?: unknown } }).cf;
        const check = readCheck(url, cf?.country);
        if (check) env.CHECKS?.writeDataPoint(dataPoint(check));
      }
    } catch {
      // Counting never stands in a check's way.
    }
    return toLatest();
  },
};

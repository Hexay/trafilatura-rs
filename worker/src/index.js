// GET /extract?url=...&<options>  or  POST /extract?<options> with the HTML as body. Responses: the extracted
// document (200), or text/plain with the reason (4xx/5xx). See worker/README.md.
import module from "../build/trafilatura_rs.wasm";
import { Extractor, Status } from "./extractor.js";
import { CONTENT_TYPES, OptionError, optionsFromQuery } from "./options.js";
import { PageError, fetchPage, parseTarget, readBody } from "./page.js";
import { USAGE } from "./usage.js";

const CACHE_SECONDS = 3600;
const UNSUPPORTED_PREFIX = "this page needs a helper that only Python trafilatura has so far: ";
const FAILURES = {
  [Status.NO_CONTENT]: [422, "no main content found"],
  [Status.BAD_REQUEST]: [400, null],
  [Status.EXTRACTION_ERROR]: [422, null],
  [Status.UNSUPPORTED]: [501, null],
};

let extractor;

function plain(text, status) {
  return new Response(text + "\n", { status, headers: { "content-type": "text/plain; charset=utf-8" } });
}

function extract(html, options) {
  extractor ??= new Extractor(module);
  let result;
  try {
    result = extractor.extract(html, options);
  } catch (error) {
    extractor = undefined; // a trap leaves the instance unusable
    return plain(`extractor crashed: ${error.message}`, 500);
  }
  if (result.status !== Status.OK) {
    const [status, message] = FAILURES[result.status];
    const reason = result.status === Status.UNSUPPORTED ? `${UNSUPPORTED_PREFIX}${result.text}` : result.text;
    return plain(message ?? reason, status);
  }
  return new Response(result.text, {
    headers: {
      "content-type": CONTENT_TYPES[options.output_format],
      "cache-control": `public, max-age=${CACHE_SECONDS}`,
    },
  });
}

async function extractUrl(request, url, ctx) {
  const target = parseTarget(url.searchParams.get("url") ?? "");
  const options = { ...optionsFromQuery(url.searchParams), url: target.href };
  const cached = await caches.default.match(request);
  if (cached) return cached;
  const response = extract(await fetchPage(target), options);
  if (response.ok) ctx.waitUntil(caches.default.put(request, response.clone()));
  return response;
}

async function extractBody(request, url) {
  const options = optionsFromQuery(url.searchParams);
  if (url.searchParams.has("url")) options.url = parseTarget(url.searchParams.get("url")).href;
  return extract(await readBody(request), options);
}

export default {
  async fetch(request, _env, ctx) {
    const url = new URL(request.url);
    try {
      if (url.pathname === "/" && request.method === "GET") return plain(USAGE, 200);
      if (url.pathname !== "/extract") return plain("not found", 404);
      if (request.method === "GET") return await extractUrl(request, url, ctx);
      if (request.method === "POST") return await extractBody(request, url);
      return plain("use GET or POST", 405);
    } catch (error) {
      if (error instanceof OptionError) return plain(error.message, 400);
      if (error instanceof PageError) return plain(error.message, error.status);
      throw error;
    }
  },
};

// Fetching a page and decoding it to the string the extractor takes.
const MAX_BYTES = 5 * 1024 * 1024;
const REQUEST_HEADERS = {
  accept: "text/html,application/xhtml+xml",
  "user-agent": "trafilatura-rs-worker (+https://github.com/Hexay/trafilatura-rs)",
};
const META_CHARSET = /<meta[^>]+charset\s*=\s*["']?\s*([\w-]+)/i;

export class PageError extends Error {
  constructor(message, status) {
    super(message);
    this.status = status;
  }
}

export function parseTarget(raw) {
  let target;
  try {
    target = new URL(raw);
  } catch {
    throw new PageError("url is not a valid URL", 400);
  }
  if (target.protocol !== "http:" && target.protocol !== "https:") {
    throw new PageError("url must be http or https", 400);
  }
  return target;
}

function decoderFor(label) {
  try {
    return new TextDecoder(label);
  } catch {
    return new TextDecoder();
  }
}

// Charset from the Content-Type header, else a <meta> declaration in the first 2 kB, else UTF-8.
export function decodeHtml(bytes, contentType) {
  const declared = /charset\s*=\s*"?([\w-]+)/i.exec(contentType ?? "")?.[1];
  if (declared) return decoderFor(declared).decode(bytes);
  const head = new TextDecoder("latin1").decode(bytes.subarray(0, 2048));
  return decoderFor(META_CHARSET.exec(head)?.[1] ?? "utf-8").decode(bytes);
}

export async function readBody(response) {
  const bytes = new Uint8Array(await response.arrayBuffer());
  if (bytes.length > MAX_BYTES) throw new PageError("page is larger than 5 MB", 413);
  return decodeHtml(bytes, response.headers.get("content-type"));
}

export async function fetchPage(target) {
  let response;
  try {
    response = await fetch(target, { headers: REQUEST_HEADERS, redirect: "follow" });
  } catch (error) {
    throw new PageError(`could not fetch the page: ${error.message}`, 502);
  }
  if (!response.ok) throw new PageError(`the page answered ${response.status}`, 502);
  return readBody(response);
}

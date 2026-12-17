# trafilatura-rs on Cloudflare Workers

An HTTP API for main-text extraction, running the WebAssembly build of trafilatura-rs (`docs/wasm.md`).

```
GET  /extract?url=https://example.org/article&output_format=markdown
POST /extract?output_format=json&include_links=1        (HTML as the request body)
```

Options are `trafilatura.extract` names: `output_format` (txt, markdown, json, xml, html, csv; default txt),
`favor_precision`, `favor_recall`, `fast`, `include_comments`, `include_tables`, `include_links`, `include_images`
and `include_formatting` (`1`/`true` or `0`/`false`). With POST, `url` sets the page's address for link resolution.

| Status | Meaning |
|---|---|
| 200 | the extracted document; GET responses are cached for an hour |
| 400 | bad `url` or option |
| 413 | page larger than 5 MB |
| 422 | no main content found, or trafilatura raises on this page |
| 501 | the page needs a helper only Python trafilatura has so far (see Limits in `docs/wasm.md`) |
| 502 | the page could not be fetched |

The page is decoded with the charset of its Content-Type header, else of a `<meta>` declaration in its first 2 kB,
else as UTF-8.

## Running

```bash
WASI_SDK_PATH=/opt/wasi-sdk worker/build.sh   # writes worker/build/trafilatura_rs.wasm
cd worker
npm install
npm test          # Node: extractor, options and decoding
npm run dev       # local Workers runtime
npm run deploy    # needs a Cloudflare account (wrangler login)
```

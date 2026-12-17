# WebAssembly build

`crates/trafilatura-rs-wasm` exports trafilatura 2.3.1's `extract` for `wasm32-wasip1` hosts. `worker/` is a
Cloudflare Worker built on it (see `worker/README.md`).

## Building

Needs [wasi-sdk](https://github.com/WebAssembly/wasi-sdk) (checked with wasi-sdk 35) and
`rustup target add wasm32-wasip1`.

```bash
WASI_SDK_PATH=/opt/wasi-sdk tools/build_wasm.sh -p trafilatura-rs-wasm   # any cargo package; output in target-wasm/
WASI_SDK_PATH=/opt/wasi-sdk worker/build.sh                              # stripped module for the Worker
```

How the libxml2 build differs on this target is in `crates/libxml2-sys/PATCHES.md` ("WebAssembly").

## Calling protocol

The module is a WASI reactor: call `_initialize` once, then:

| export | meaning |
|---|---|
| `trs_alloc(len) -> ptr` | buffer for the caller to fill |
| `trs_free(ptr, len)` | release a `trs_alloc` buffer |
| `trs_extract(html, html_len, options, options_len) -> status` | both inputs UTF-8; `options` is a JSON object |
| `trs_result_ptr()`, `trs_result_len()` | UTF-8 output or error message of the last call, valid until the next one |

Status: 0 output, 1 no content (Python returns `None`), 2 bad input or options, 3 extraction error (Python raises),
4 a Python-only helper was needed.

Options are `trafilatura.extract` keyword arguments: `output_format` (txt, markdown, json, xml, html, csv),
`favor_precision`, `favor_recall`, `fast`, `include_comments`, `include_tables`, `include_links`, `include_images`,
`include_formatting`, `with_metadata`, `url` and `max_date` (today as `YYYY-MM-DD`, required with `with_metadata`).
Unknown names are rejected. Each call has its own deduplication state.

The only WASI imports the extractor reaches are the clock, randomness and stderr (`worker/src/wasi.js`). A trap
leaves the instance unusable; instantiate again.

## Limits

No Python is available, so the leaves listed in `crates/trafilatura-rs/src/hooks.rs` answer status 4:

- `with_metadata` on most real pages (courlan's URL validation and domain extraction).
- `include_links` with `url` on pages whose links the native resolver leaves to courlan.
- `target_language` is not exposed.

The input is a string, so output equals Python trafilatura's for `extract(str)`, not for raw bytes: the caller
does the charset decoding.

## Parity

`tools/parity_wasm.sh /abs/docs.jsonl` runs the harness as a WASI command under wasmtime and compares its output
with the native harness, byte for byte. Use wasmtime: Node 22's `node:wasi` segfaults on some corpus pages that V8
itself runs correctly.

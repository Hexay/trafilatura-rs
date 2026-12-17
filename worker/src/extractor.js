// JavaScript side of the trs_* protocol (docs/wasm.md).
import { wasiImports } from "./wasi.js";

export const Status = { OK: 0, NO_CONTENT: 1, BAD_REQUEST: 2, EXTRACTION_ERROR: 3, UNSUPPORTED: 4 };

const encoder = new TextEncoder();
const decoder = new TextDecoder();

export class Extractor {
  constructor(module) {
    const instance = new WebAssembly.Instance(module, {
      wasi_snapshot_preview1: wasiImports(() => instance.exports.memory),
    });
    instance.exports._initialize?.();
    this.exports = instance.exports;
  }

  #copyIn(text) {
    const data = encoder.encode(text);
    const ptr = this.exports.trs_alloc(data.length);
    new Uint8Array(this.exports.memory.buffer, ptr, data.length).set(data);
    return [ptr, data.length];
  }

  // Returns { status, text }: the output for OK, the reason otherwise. Throws if the module traps, after which
  // this instance must be discarded.
  extract(html, options = {}) {
    const { trs_extract, trs_free, trs_result_ptr, trs_result_len, memory } = this.exports;
    const [htmlPtr, htmlLen] = this.#copyIn(html);
    const [optionsPtr, optionsLen] = this.#copyIn(JSON.stringify(options));
    try {
      const status = trs_extract(htmlPtr, htmlLen, optionsPtr, optionsLen);
      const text = decoder.decode(new Uint8Array(memory.buffer, trs_result_ptr(), trs_result_len()));
      return { status, text };
    } finally {
      trs_free(htmlPtr, htmlLen);
      trs_free(optionsPtr, optionsLen);
    }
  }
}

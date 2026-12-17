#!/usr/bin/env bash
# Compare the wasm32-wasip1 harness with the native one, byte for byte, on a docs.jsonl corpus.
# Usage: tools/parity_wasm.sh /abs/docs.jsonl [mode:config ...]   (default jobs below; needs both harness builds)
set -uo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
docs=${1:?docs.jsonl}
shift
(($#)) || set -- final2:balanced final2:fineweb final2:recall final2:fast final2:balanced_comments final:fineweb
wasm=${WASM_HARNESS:-$root/target-wasm/wasm32-wasip1/release/harness.wasm}
native=${HARNESS:-$root/target/release/harness}
out=${OUT:-$root/target-wasm/parity}
mkdir -p "$out"
failed=0
for job in "$@"; do
  mode=${job%%:*} cfg=${job##*:}
  # wasmtime, not node:wasi: Node 22's WASI segfaults on some corpus pages that V8 itself runs fine
  "${WASMTIME:-wasmtime}" run --dir / "$wasm" "$mode" "$docs" "$out/wasm_${mode}_$cfg.jsonl" "$cfg" || failed=1
  "$native" "$mode" "$docs" "$out/native_${mode}_$cfg.jsonl" "$cfg" || failed=1
  if cmp -s "$out/native_${mode}_$cfg.jsonl" "$out/wasm_${mode}_$cfg.jsonl"; then
    echo "$job: identical ($(wc -l < "$out/wasm_${mode}_$cfg.jsonl") docs)"
  else
    echo "$job: DIFFERENT"
    failed=1
  fi
done
exit $failed

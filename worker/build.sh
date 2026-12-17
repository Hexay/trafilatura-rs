#!/usr/bin/env bash
# Build the extractor for wasm32-wasip1 and put the stripped module at worker/build/trafilatura_rs.wasm.
# Usage: WASI_SDK_PATH=/opt/wasi-sdk worker/build.sh
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target-wasm}"
"$root/tools/build_wasm.sh" -p trafilatura-rs-wasm
mkdir -p "$root/worker/build"
"$WASI_SDK_PATH/bin/llvm-strip" -o "$root/worker/build/trafilatura_rs.wasm" \
  "$CARGO_TARGET_DIR/wasm32-wasip1/${PROFILE:-release}/trafilatura_rs_wasm.wasm"
ls -l "$root/worker/build/trafilatura_rs.wasm"

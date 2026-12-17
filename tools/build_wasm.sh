#!/usr/bin/env bash
# Build for wasm32-wasip1 (see docs/wasm.md). Usage: WASI_SDK_PATH=/opt/wasi-sdk tools/build_wasm.sh [-p crate] [cargo args]
set -euo pipefail
: "${WASI_SDK_PATH:?set WASI_SDK_PATH to a wasi-sdk root (github.com/WebAssembly/wasi-sdk)}"
cd "$(dirname "$0")/.."
export CC_wasm32_wasip1="$WASI_SDK_PATH/bin/clang" AR_wasm32_wasip1="$WASI_SDK_PATH/bin/llvm-ar"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-target-wasm}"
exec cargo build --target wasm32-wasip1 --profile "${PROFILE:-release}" "$@"

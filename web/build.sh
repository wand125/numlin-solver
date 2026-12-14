#!/usr/bin/env bash
set -euo pipefail
WEB_DIR="$(cd "$(dirname "$0")" && pwd)"
# Engine sources: checkouts of wand125/cspuz_core and wand125/rowscan_dfs at the
# revisions pinned in ../Cargo.toml. Override the locations with these variables.
CSPUZ_CORE_DIR="${CSPUZ_CORE_DIR:-$WEB_DIR/../../cspuz_core}"
ROWSCAN_DFS_DIR="${ROWSCAN_DFS_DIR:-$WEB_DIR/../../rowscan_dfs}"
case "${1:-}" in
    ""|--sat-only|--dfs-only) ;;
    *) echo "usage: $0 [--sat-only|--dfs-only]" >&2; exit 2 ;;
esac
if [[ "${1:-}" != "--dfs-only" && ! -d "$CSPUZ_CORE_DIR" ]]; then
    echo "missing $CSPUZ_CORE_DIR (see web/README.md, Build)" >&2; exit 2
fi
if [[ "${1:-}" != "--sat-only" && ! -d "$ROWSCAN_DFS_DIR/wasm" ]]; then
    echo "missing $ROWSCAN_DFS_DIR/wasm (see web/README.md, Build)" >&2; exit 2
fi
# Keep Emscripten's writable cache inside the allowed workspace. Seed the SDK
# sysroot once; EM_CACHE can be overridden for another installed SDK.
if [[ -z "${EM_CACHE:-}" ]]; then
    EM_CACHE="$WEB_DIR/.cache/emscripten"
    if [[ ! -d "$EM_CACHE/sysroot" ]]; then
        SDK_CACHE="$(em-config CACHE)"
        mkdir -p "$EM_CACHE"
        cp -R "$SDK_CACHE/" "$EM_CACHE/"
    fi
    export EM_CACHE
fi
export CARGO_TARGET_WASM32_UNKNOWN_EMSCRIPTEN_LINKER="$WEB_DIR/tools/emcc_wrapper.py"
export CARGO_ENCODED_RUSTFLAGS="$(python3 - <<'PY'
print('\x1f'.join(['-C', 'panic=abort', '-C', 'link-args=-s MODULARIZE=1 -s EXPORT_ES6=1 -s ALLOW_MEMORY_GROWTH=1 -s INITIAL_MEMORY=268435456 -s STACK_SIZE=16777216 -s FILESYSTEM=0 -s ENVIRONMENT=web,worker,node -s EXPORTED_RUNTIME_METHODS=HEAPU8 -sDEFAULT_TO_CXX=1']))
PY
)"
if [[ "${1:-}" != "--dfs-only" ]]; then
    cd "$CSPUZ_CORE_DIR"
    nice -n 15 cargo build -j 4 --lib -p cspuz_solver_backend --target wasm32-unknown-emscripten --release --no-default-features
    cp target/wasm32-unknown-emscripten/release/deps/cspuz_solver_backend.{js,wasm} "$WEB_DIR/www/"
fi
if [[ "${1:-}" == "--sat-only" ]]; then
    exit 0
fi
export CARGO_TARGET_WASM32_UNKNOWN_EMSCRIPTEN_LINKER="$ROWSCAN_DFS_DIR/wasm/emcc-link.py"
# Keep the source tree read-only, including Cargo's generated build artifacts.
export CARGO_TARGET_DIR="$WEB_DIR/.cache/rowscan_dfs-target"
cd "$ROWSCAN_DFS_DIR/wasm"
nice -n 15 cargo build -j 4 --lib --locked --target wasm32-unknown-emscripten --release
cp "$CARGO_TARGET_DIR/wasm32-unknown-emscripten/release/deps/dfs_solver."{js,wasm} "$WEB_DIR/www/"

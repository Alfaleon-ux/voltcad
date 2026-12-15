#!/bin/sh
# Build the VoltCAD WASM bundle and assemble app/web/dist/ for Cloudflare Workers.
set -eu

export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:$PATH"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

command -v cargo >/dev/null 2>&1 || { echo "error: cargo not found in PATH" >&2; exit 1; }
command -v wasm-bindgen >/dev/null 2>&1 || { echo "error: wasm-bindgen not found in PATH" >&2; exit 1; }

if [ -z "${CARGO_TARGET_DIR:-}" ]; then
  if mkdir -p "$ROOT/target/.probe" 2>/dev/null; then
    rmdir "$ROOT/target/.probe"
    CARGO_TARGET_DIR="$ROOT/target"
  else
    CARGO_TARGET_DIR="/tmp/voltcad-wasm-target"
  fi
fi
export CARGO_TARGET_DIR

echo "==> Building voltcad (wasm32-unknown-unknown, release) in $CARGO_TARGET_DIR"
cargo build -p voltcad-app --bin voltcad --target wasm32-unknown-unknown --release

rm -rf web/dist
mkdir -p web/dist/pkg web/dist/content

echo "==> Running wasm-bindgen"
wasm-bindgen --target web --no-typescript --out-dir web/dist/pkg \
  "$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/voltcad.wasm"

if command -v wasm-opt >/dev/null 2>&1; then
  echo "==> Optimizing WASM with wasm-opt -Oz"
  wasm-opt -Oz -o web/dist/pkg/voltcad_bg.wasm.opt web/dist/pkg/voltcad_bg.wasm
  mv web/dist/pkg/voltcad_bg.wasm.opt web/dist/pkg/voltcad_bg.wasm
else
  echo "==> wasm-opt not found; skipping post-bindgen optimization"
fi

cp -R web/public/. web/dist/
cp assets/icon/icon_128.png web/dist/favicon.png
cp content/learning.json web/dist/content/learning.json

BUILD_ID="$(date -u +%Y%m%d%H%M%S)"
if command -v git >/dev/null 2>&1; then
  SHORT_SHA="$(git rev-parse --short HEAD 2>/dev/null || true)"
  if [ -n "$SHORT_SHA" ]; then
    BUILD_ID="${BUILD_ID}-${SHORT_SHA}"
  fi
fi

if command -v node >/dev/null 2>&1; then
  BUILD_ID="$BUILD_ID" node -e '
    const fs = require("fs");
    const p = "web/dist/app.js";
    fs.writeFileSync(p, fs.readFileSync(p, "utf8").replaceAll("__BUILD_ID__", process.env.BUILD_ID));
  '
else
  sed "s/__BUILD_ID__/$BUILD_ID/g" web/dist/app.js > web/dist/app.js.tmp
  mv web/dist/app.js.tmp web/dist/app.js
fi

RAW_BYTES=$(wc -c < web/dist/pkg/voltcad_bg.wasm | tr -d ' ')
GZ_BYTES=$(gzip -c web/dist/pkg/voltcad_bg.wasm | wc -c | tr -d ' ')
echo "==> web/dist ready (build $BUILD_ID)"
echo "    voltcad_bg.wasm: ${RAW_BYTES} bytes raw, ${GZ_BYTES} bytes gzip"
ls -lh web/dist web/dist/pkg web/dist/content

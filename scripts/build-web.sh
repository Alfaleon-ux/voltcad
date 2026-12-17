#!/bin/sh
# Build the VoltCAD WASM bundle and assemble web/dist/ for Cloudflare Workers.
# Self-bootstraps Rust, wasm32-unknown-unknown, and wasm-bindgen when run on clean CI hosts (e.g. Cloudflare Workers Builds).
set -eu

export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:$PATH"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

# 1. Install Rust toolchain if missing (e.g. Cloudflare Workers Builds Linux container)
if ! command -v cargo >/dev/null 2>&1; then
  echo "==> Installing Rust toolchain via rustup"
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain stable
  export PATH="$HOME/.cargo/bin:$PATH"
fi

# 2. Ensure wasm32-unknown-unknown target is installed
if command -v rustup >/dev/null 2>&1; then
  if ! rustup target list --installed | grep -qx "wasm32-unknown-unknown"; then
    echo "==> Adding wasm32-unknown-unknown target"
    rustup target add wasm32-unknown-unknown
  fi
fi

# 3. Detect exact wasm-bindgen version from Cargo.lock (fallback 0.2.130)
WB_VER=""
if [ -f Cargo.lock ]; then
  WB_VER="$(awk '/^name = "wasm-bindgen"$/{getline; if ($1 == "version") { gsub(/"/, "", $3); print $3; exit }}' Cargo.lock)"
fi
WB_VER="${WB_VER:-0.2.130}"

install_wasm_bindgen() {
  OS="$(uname -s)"
  ARCH="$(uname -m)"
  TRIPLE=""
  case "$OS:$ARCH" in
    Linux:x86_64)   TRIPLE="x86_64-unknown-linux-musl" ;;
    Linux:aarch64)  TRIPLE="aarch64-unknown-linux-musl" ;;
    Linux:arm64)    TRIPLE="aarch64-unknown-linux-musl" ;;
    Darwin:arm64)   TRIPLE="aarch64-apple-darwin" ;;
    Darwin:x86_64)  TRIPLE="x86_64-apple-darwin" ;;
  esac

  mkdir -p "$HOME/.cargo/bin"
  if [ -n "$TRIPLE" ] && command -v curl >/dev/null 2>&1; then
    URL="https://github.com/wasm-bindgen/wasm-bindgen/releases/download/${WB_VER}/wasm-bindgen-${WB_VER}-${TRIPLE}.tar.gz"
    TMP_DIR="$(mktemp -d)"
    echo "==> Downloading wasm-bindgen ${WB_VER} (${TRIPLE})"
    if curl --proto '=https' --tlsv1.2 -fsSL "$URL" -o "$TMP_DIR/wb.tar.gz" \
      && tar -xzf "$TMP_DIR/wb.tar.gz" -C "$TMP_DIR" \
      && [ -f "$TMP_DIR/wasm-bindgen-${WB_VER}-${TRIPLE}/wasm-bindgen" ]; then
      cp "$TMP_DIR/wasm-bindgen-${WB_VER}-${TRIPLE}/wasm-bindgen" "$HOME/.cargo/bin/wasm-bindgen"
      chmod +x "$HOME/.cargo/bin/wasm-bindgen"
      rm -rf "$TMP_DIR"
      return 0
    fi
    rm -rf "$TMP_DIR"
  fi

  echo "==> Installing wasm-bindgen-cli ${WB_VER} via cargo"
  cargo install --locked wasm-bindgen-cli --version "$WB_VER"
}

NEED_WB=0
if ! command -v wasm-bindgen >/dev/null 2>&1; then
  NEED_WB=1
else
  CUR_WB="$(wasm-bindgen --version | awk '{print $2}')"
  if [ "$CUR_WB" != "$WB_VER" ]; then
    echo "==> wasm-bindgen ${CUR_WB} != ${WB_VER}; updating"
    NEED_WB=1
  fi
fi

if [ "$NEED_WB" -eq 1 ]; then
  install_wasm_bindgen
fi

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

echo "==> Building voltcad (wasm32-unknown-unknown, release-wasm) in $CARGO_TARGET_DIR"
cargo build -p voltcad-app --bin voltcad --target wasm32-unknown-unknown --profile release-wasm

rm -rf web/dist
mkdir -p web/dist/pkg web/dist/content

echo "==> Running wasm-bindgen"
wasm-bindgen --target web --no-typescript --out-dir web/dist/pkg \
  "$CARGO_TARGET_DIR/wasm32-unknown-unknown/release-wasm/voltcad.wasm"

if command -v wasm-opt >/dev/null 2>&1; then
  echo "==> Optimizing WASM with wasm-opt -Oz"
  wasm-opt -Oz -o web/dist/pkg/voltcad_bg.wasm.opt web/dist/pkg/voltcad_bg.wasm
  mv web/dist/pkg/voltcad_bg.wasm.opt web/dist/pkg/voltcad_bg.wasm
else
  echo "==> wasm-opt not found; skipping post-bindgen optimization"
fi

cp -R web/public/. web/dist/
cp assets/icon/icon_128.png web/dist/favicon.png
if command -v node >/dev/null 2>&1; then
  node scripts/split-content.mjs web/dist/content
else
  cp content/learning.json web/dist/content/learning.json
fi

APP_VERSION="$(awk -F'"' '/^version =/{print $2; exit}' Cargo.toml)"
APP_VERSION="${APP_VERSION:-1.7.1}"

BUILD_ID="$(date -u +%Y%m%d%H%M%S)"
if command -v git >/dev/null 2>&1; then
  SHORT_SHA="$(git rev-parse --short HEAD 2>/dev/null || true)"
  if [ -n "$SHORT_SHA" ]; then
    BUILD_ID="${BUILD_ID}-${SHORT_SHA}"
  fi
fi

if command -v node >/dev/null 2>&1; then
  BUILD_ID="$BUILD_ID" APP_VERSION="$APP_VERSION" node -e '
    const fs = require("fs");
    const p = "web/dist/app.js";
    fs.writeFileSync(p, fs.readFileSync(p, "utf8").replaceAll("__BUILD_ID__", process.env.BUILD_ID));
    const idx = "web/dist/index.html";
    fs.writeFileSync(idx, fs.readFileSync(idx, "utf8").replaceAll("__APP_VERSION__", process.env.APP_VERSION));
  '
else
  sed "s/__BUILD_ID__/$BUILD_ID/g" web/dist/app.js > web/dist/app.js.tmp
  mv web/dist/app.js.tmp web/dist/app.js
  sed "s/__APP_VERSION__/$APP_VERSION/g" web/dist/index.html > web/dist/index.html.tmp
  mv web/dist/index.html.tmp web/dist/index.html
fi

test -f web/dist/index.html || { echo "error: web/dist/index.html missing" >&2; exit 1; }
test -f web/dist/pkg/voltcad_bg.wasm || { echo "error: web/dist/pkg/voltcad_bg.wasm missing" >&2; exit 1; }

RAW_BYTES=$(wc -c < web/dist/pkg/voltcad_bg.wasm | tr -d ' ')
GZ_BYTES=$(gzip -c web/dist/pkg/voltcad_bg.wasm | wc -c | tr -d ' ')
echo "==> web/dist ready (build $BUILD_ID, v$APP_VERSION)"
echo "    voltcad_bg.wasm: ${RAW_BYTES} bytes raw, ${GZ_BYTES} bytes gzip"
ls -lh web/dist web/dist/pkg web/dist/content

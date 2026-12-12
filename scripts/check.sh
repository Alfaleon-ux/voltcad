#!/bin/sh
# The workspace acceptance checks in one go: tests, core for wasm, app for web and Windows, no UI in core.
set -eu
cd "$(dirname "$0")/.."
echo "==> cargo test --workspace"
cargo test --workspace
echo "==> voltcad-core for wasm32"
cargo build -p voltcad-core --target wasm32-unknown-unknown
echo "==> voltcad-app for the web (check)"
cargo check -p voltcad-app --target wasm32-unknown-unknown
echo "==> voltcad-app for Windows (check)"
cargo check -p voltcad-app --target x86_64-pc-windows-msvc
echo "==> no egui in voltcad-core outside the egui feature"
if grep -rn "egui::" crates/voltcad-core/src | grep -v "^crates/voltcad-core/src/geom.rs"; then
  echo "egui used outside geom.rs" >&2
  exit 1
fi
echo "All checks passed."

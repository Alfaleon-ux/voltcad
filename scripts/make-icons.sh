#!/bin/sh
# Render the Voltå icon PNGs from the app itself and build assets/VoltCAD.icns (macOS iconutil).
set -eu
cd "$(dirname "$0")/.."
cargo build -p voltcad-app
mkdir -p assets/icon
./target/debug/voltcad --icons assets/icon
SET="$(mktemp -d)/VoltCAD.iconset"
mkdir -p "$SET"
for s in 16 32 128 256 512; do
  cp "assets/icon/icon_${s}.png" "$SET/icon_${s}x${s}.png"
  d=$((s * 2))
  cp "assets/icon/icon_${d}.png" "$SET/icon_${s}x${s}@2x.png"
done
iconutil -c icns "$SET" -o assets/VoltCAD.icns
cp assets/icon/icon_512.png assets/VoltCAD.png
echo "assets/VoltCAD.icns written"

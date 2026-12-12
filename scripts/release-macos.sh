#!/bin/sh
# Build VoltCAD for macOS: universal binary (Apple silicon + Intel) → VoltCAD.app + VoltCAD.dmg with
# cargo-packager → Developer ID signing with the hardened runtime → notarization → stapling.
# Signing and notarization are skipped (with a note) when no certificate or notary profile is present.
#
# Needs: rustup targets aarch64-apple-darwin and x86_64-apple-darwin, `cargo install cargo-packager`.
# Optional: SIGN_ID="Developer ID Application: Name (TEAMID)" and a notarytool keychain profile named
# VOLTCAD_NOTARY (xcrun notarytool store-credentials VOLTCAD_NOTARY ...).
set -eu
cd "$(dirname "$0")/.."
OUT=target/release-macos
mkdir -p "$OUT"

echo "==> universal binary"
rustup target add aarch64-apple-darwin x86_64-apple-darwin
cargo build --release -p voltcad-app --target aarch64-apple-darwin
cargo build --release -p voltcad-app --target x86_64-apple-darwin
mkdir -p target/release
lipo -create -output target/release/voltcad \
  target/aarch64-apple-darwin/release/voltcad target/x86_64-apple-darwin/release/voltcad
lipo -info target/release/voltcad

echo "==> icons"
[ -f assets/VoltCAD.icns ] || sh scripts/make-icons.sh

echo "==> bundle (.app and .dmg)"
if ! command -v cargo-packager >/dev/null 2>&1; then
  echo "cargo-packager is not installed: cargo install cargo-packager --locked" >&2
  exit 1
fi
# The binary is already built (universal); packager only bundles it.
cargo packager --release -p voltcad-app --formats app --out-dir "$OUT"
APP="$OUT/VoltCAD.app"
cp packaging/PrivacyInfo.xcprivacy "$APP/Contents/Resources/"

SIGN_ID="${SIGN_ID:-$(security find-identity -v -p codesigning 2>/dev/null | sed -n 's/.*"\(Developer ID Application:[^"]*\)".*/\1/p' | head -n 1)}"
if [ -n "$SIGN_ID" ]; then
  echo "==> sign: $SIGN_ID"
  codesign --force --options runtime --timestamp --entitlements packaging/VoltCAD.entitlements --sign "$SIGN_ID" "$APP"
  codesign --verify --strict --verbose=2 "$APP"
else
  echo "==> no Developer ID certificate found: skipping signing (the app runs locally, Gatekeeper will warn)"
fi

echo "==> dmg"
cargo packager --release -p voltcad-app --formats dmg --out-dir "$OUT" || true
# Without a logged-in Finder the cosmetic window-layout step times out and leaves rw.*.dmg: finish it here.
for rw in "$OUT"/rw.*.dmg; do
  [ -f "$rw" ] || continue
  final="$OUT/$(basename "$rw" | sed 's/^rw\.//')"
  [ -f "$final" ] || hdiutil convert "$rw" -format UDZO -o "$final"
done
DMG="$(ls "$OUT"/*.dmg | grep -v '/rw\.' | head -n 1)"

if [ -n "$SIGN_ID" ] && xcrun notarytool history --keychain-profile VOLTCAD_NOTARY >/dev/null 2>&1; then
  echo "==> notarize"
  codesign --force --timestamp --sign "$SIGN_ID" "$DMG"
  xcrun notarytool submit "$DMG" --keychain-profile VOLTCAD_NOTARY --wait
  xcrun stapler staple "$DMG"
  xcrun stapler staple "$APP"
  spctl --assess --type execute -vv "$APP"
else
  echo "==> no notary profile VOLTCAD_NOTARY (or not signed): skipping notarization"
fi
echo "Done: $APP and $DMG"

#!/usr/bin/env bash
set -euo pipefail
[[ "$(uname -s)" == Darwin ]] || { echo "A Mac with Xcode Command Line Tools is required." >&2; exit 2; }
root=$(cd "$(dirname "$0")/../.." && pwd -P)
cd "$root"
export MACOSX_DEPLOYMENT_TARGET=13.0
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target/mac-preview}"
mkdir -p "$root/release"
stage=$(mktemp -d "$root/release/macos-build.XXXXXXXX")
trap 'rm -rf -- "$stage"' EXIT
app="$stage/GooseDesk.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$stage/GooseDesk.iconset"
(cd crates/ui && trunk build --release --locked --dist "$stage/web")
test -s "$stage/web/index.html"
find "$stage/web" -name '*.wasm' | grep -q .
# Stage the fresh Trunk dist only (never copy workspace files, stores, or keys).
ditto "$stage/web" "$app/Contents/Resources/web"
version=$(python3 -c 'import json; print(json.load(open("apps/desktop/tauri.conf.json"))["version"])')
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
for arch in aarch64 x86_64; do
  cargo build --locked --release --manifest-path apps/desktop/Cargo.toml --target "$arch-apple-darwin"
done
xcrun lipo -create "$CARGO_TARGET_DIR/aarch64-apple-darwin/release/goosedesk" \
  "$CARGO_TARGET_DIR/x86_64-apple-darwin/release/goosedesk" -output "$app/Contents/MacOS/GooseDesk"
xcrun lipo "$app/Contents/MacOS/GooseDesk" -verify_arch arm64 x86_64
for n in 16 32 128 256 512; do
  sips -z "$n" "$n" apps/desktop/icons/icon.png --out "$stage/GooseDesk.iconset/icon_${n}x${n}.png" >/dev/null
  sips -z "$((n*2))" "$((n*2))" apps/desktop/icons/icon.png --out "$stage/GooseDesk.iconset/icon_${n}x${n}@2x.png" >/dev/null
done
iconutil -c icns "$stage/GooseDesk.iconset" -o "$app/Contents/Resources/GooseDesk.icns"
python3 - "$version" "$app/Contents/Info.plist" <<'PY'
import plistlib, sys
v, output = sys.argv[1:]
with open(output, 'wb') as f:
    plistlib.dump(dict(CFBundleName='GooseDesk', CFBundleDisplayName='GooseDesk',
        CFBundleExecutable='GooseDesk', CFBundleIdentifier='io.github.goosevv.goosedesk',
        CFBundlePackageType='APPL', CFBundleInfoDictionaryVersion='6.0', CFBundleVersion=v,
        CFBundleShortVersionString=v, CFBundleIconFile='GooseDesk.icns',
        LSMinimumSystemVersion='13.0', NSHighResolutionCapable=True,
        NSAppTransportSecurity={'NSAllowsLocalNetworking': True},
        LSApplicationCategoryType='public.app-category.productivity'), f)
PY
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - "$app"
codesign --verify --strict --verbose=2 "$app"
# This preview is ad-hoc signed. Never publish it to a stable update feed.
zip="$root/release/GooseDesk-$version-macos-universal-preview.zip"
ditto -c -k --sequesterRsrc --keepParent "$app" "$stage/preview.zip"
mv "$stage/preview.zip" "$zip"
(cd "$root/release" && shasum -a 256 "$(basename "$zip")" > "$(basename "$zip").sha256")
echo "$zip"

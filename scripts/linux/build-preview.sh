#!/usr/bin/env bash
set -euo pipefail
# Preview baseline is Ubuntu 24.04 amd64, not a generic static Linux binary.
[[ "$(uname -s)" == Linux && "$(uname -m)" == x86_64 ]] || {
  echo "Build on x86_64 Linux with WebKitGTK 4.1 development libraries." >&2
  exit 2
}
pkg-config --exists webkit2gtk-4.1 gtk+-3.0
root="$(cd "$(dirname "$0")/../.." && pwd -P)"
cd "$root"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target/linux-preview}"
mkdir -p "$root/release"
stage="$(mktemp -d "$root/release/linux-build.XXXXXXXX")"
trap 'rm -rf -- "$stage"' EXIT
pkg="$stage/pkg"
install -d "$pkg/usr/bin" "$pkg/usr/lib/goosedesk" "$pkg/DEBIAN"
install -d "$pkg/usr/share/applications" "$pkg/usr/share/icons/hicolor/256x256/apps"
(cd crates/ui && trunk build --locked --release --dist "$stage/web")
test -s "$stage/web/index.html"
test -n "$(find "$stage/web" -type f -name '*.wasm' -print -quit)"
cp -R "$stage/web" "$pkg/usr/lib/goosedesk/web"
cargo build --locked --release --features linux-native --manifest-path apps/desktop/Cargo.toml
install -m755 "$CARGO_TARGET_DIR/release/goosedesk" "$pkg/usr/bin/goosedesk"
app_id=io.github.goosevv.goosedesk
install -m644 "scripts/linux/$app_id.desktop" "$pkg/usr/share/applications/$app_id.desktop"
install -m644 apps/desktop/icons/icon.png "$pkg/usr/share/icons/hicolor/256x256/apps/$app_id.png"

version="$(python3 -c 'import json; print(json.load(open("apps/desktop/tauri.conf.json"))["version"])')"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
# Compute SONAME-backed dependencies from this exact ELF on the build distro,
# including the glibc minimum and distro-specific package renames.
mkdir -p "$stage/debian"
cat > "$stage/debian/control" <<'CONTROL'
Source: goosedesk
Section: utils
Priority: optional
Maintainer: GooseDesk Contributors

Package: goosedesk
Architecture: amd64
Description: Local project maps and task planning (Linux preview)
CONTROL
depends="$(cd "$stage" && dpkg-shlibdeps -O -e "$pkg/usr/bin/goosedesk")"
[[ "$depends" == shlibs:Depends=lib* ]]
depends="${depends#shlibs:Depends=}"
cat > "$pkg/DEBIAN/control" <<CONTROL
Package: goosedesk
Version: $version
Section: utils
Priority: optional
Architecture: amd64
Maintainer: GooseDesk Contributors
Homepage: https://github.com/goosevv/GooseDesk
Depends: $depends, xdg-utils, libglib2.0-bin
Description: Local project maps and task planning (Linux preview)
 Native GTK desktop preview with offline SQLite storage.
CONTROL
deb="GooseDesk-$version-linux-amd64-preview.deb"
dpkg-deb --root-owner-group --build "$pkg" "$stage/$deb"
dpkg-deb --info "$stage/$deb"
mv "$stage/$deb" "$root/release/$deb"
(cd "$root/release" && sha256sum "$deb" > "$deb.sha256")
echo "$root/release/$deb"

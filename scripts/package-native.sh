#!/usr/bin/env bash
set -euo pipefail

version="${1:?Usage: scripts/package-native.sh VERSION WINDOWS_EXE [WEB_DIST]}"
source_exe="${2:?Provide the path to the native Windows executable}"
web="${3:-crates/ui/dist}"
loader="${4:-}"
repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Expected a three-part version" >&2; exit 2; }
test -f "$source_exe"
test -f "$web/index.html"
mkdir -p "$repo/release"
python3 - "$repo" "$version" "$source_exe" "$web" "$loader" <<'PY'
import shutil
import struct
import sys
import tempfile
import zipfile
from pathlib import Path
root, version, exe, web = [Path(x) if i != 1 else x for i, x in enumerate(sys.argv[1:5])]
loader = Path(sys.argv[5]) if sys.argv[5] else None
binary = exe.read_bytes()
if binary[:2] != b'MZ':
    raise SystemExit("Expected a Windows PE executable")
offset = struct.unpack_from("<I", binary, 0x3c)[0]
if binary[offset:offset+4] != b"PE\0\0" or struct.unpack_from("<H", binary, offset+4)[0] != 0x8664:
    raise SystemExit("Expected Windows PE x64")
if struct.unpack_from("<H", binary, offset+24+68)[0] != 2:
    raise SystemExit("Expected GUI subsystem, not a console executable")
release = root/"release"
with tempfile.TemporaryDirectory(prefix="stage-native-", dir=release) as work:
    stage = Path(work)/"GooseDesk"
    stage.mkdir()
    shutil.copy2(exe, stage/"GooseDesk.exe")
    if loader is not None:
        if not loader.is_file() or loader.name.lower() != "webview2loader.dll":
            raise SystemExit("Expected WebView2Loader.dll from the matching Windows SDK crate")
        shutil.copy2(loader, stage/"WebView2Loader.dll")
    shutil.copy2(root/"README.md", stage)
    shutil.copytree(web, stage/"web", ignore=shutil.ignore_patterns(".*", "*.sqlite*", "*.log"))
    archive = release/f"GooseDesk-{version}-portable-windows-x64.zip"
    with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as out:
        for item in sorted(stage.rglob("*")):
            if item.is_file():
                out.write(item, item.relative_to(stage.parent))
    with zipfile.ZipFile(archive) as out:
        if out.testzip() is not None:
            raise SystemExit("Corrupt ZIP")
    dst = release/"GooseDesk-native"
    if dst.exists():
        shutil.rmtree(dst)
    stage.rename(dst)
    print(archive)
PY

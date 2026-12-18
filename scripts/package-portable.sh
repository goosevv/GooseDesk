#!/usr/bin/env bash
set -euo pipefail

version="${1:-0.1.0}"
source_exe="${2:?Usage: scripts/package-portable.sh VERSION WINDOWS_EXE [WEB_DIST]}"
web="${3:-crates/ui/dist}"
repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Expected a three-part version" >&2; exit 2; }
test -f "$source_exe"
test -f "$web/index.html"
mkdir -p "$repo/release"
python3 - "$repo" "$version" "$source_exe" "$web" <<'PY'
import shutil
import sys
import tempfile
import zipfile
from pathlib import Path
root, version, exe, web = [Path(x) if i != 1 else x for i,x in enumerate(sys.argv[1:])]
if exe.read_bytes()[:2] != b'MZ':
    raise SystemExit("Expected a Windows PE executable")
release = root/"release"
with tempfile.TemporaryDirectory(prefix="stage-", dir=release) as work:
    stage = Path(work)/"GooseDesk"
    stage.mkdir()
    shutil.copy2(exe, stage/"goosedesk-server.exe")
    shutil.copy2(root/"README.md", stage)
    shutil.copy2(root/"scripts"/"Start-GooseDesk.cmd", stage)
    shutil.copytree(web, stage/"web", ignore=shutil.ignore_patterns(".*", "*.sqlite*", "*.log"))
    archive = release/f"GooseDesk-{version}-portable-windows-x64.zip"
    with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as out:
        for item in sorted(stage.rglob("*")):
            if item.is_file():
                out.write(item, item.relative_to(stage.parent))
    with zipfile.ZipFile(archive) as out:
        if out.testzip() is not None:
            raise SystemExit("Corrupt ZIP")
    dst = release/"GooseDesk"
    if dst.exists():
        shutil.rmtree(dst)
    stage.rename(dst)
    print(archive)
PY

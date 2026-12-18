#!/usr/bin/env bash
# Build a GooseDesk per-user installer from the verified Windows payload.
set -euo pipefail
if (( $# < 2 || $# > 3 )); then
  echo 'Usage: build.sh X.Y.Z PATH/TO/STAGED/GooseDesk [PATH/TO/SETUP.exe]' >&2
  exit 2
fi
version=$1
[[ $version =~ ^(0|[1-9][0-9]{0,4})\.(0|[1-9][0-9]{0,4})\.(0|[1-9][0-9]{0,4})$ ]] || {
  echo "Use a numeric X.Y.Z version" >&2; exit 2;
}
IFS=. read -r major minor patch <<< "$version"
(( major <= 65535 && minor <= 65535 && patch <= 65535 )) || {
  echo "Version components must fit Windows' version resource" >&2; exit 2;
}
script_dir=$(cd "$(dirname "$0")" && pwd)
stage_dir=$(cd "$2" && pwd)
output=${3:-"$stage_dir/../GooseDesk-Setup-$version-windows-x64.exe"}
mkdir -p "$(dirname "$output")"
output="$(cd "$(dirname "$output")" && pwd)/$(basename "$output")"
mode=()
payload=(README.md web/index.html)
if [[ -s "$stage_dir/GooseDesk.exe" ]]; then
  payload+=(GooseDesk.exe)
  mode+=(-DNATIVE_APP)
  if [[ -e "$stage_dir/WebView2Loader.dll" ]]; then
    payload+=(WebView2Loader.dll)
    mode+=(-DWITH_WEBVIEW2_LOADER)
  fi
else
  payload+=(goosedesk-server.exe Start-GooseDesk.cmd)
fi
for name in "${payload[@]}"; do
  [[ -s "$stage_dir/$name" ]] || { echo "Missing payload: $name" >&2; exit 2; }
done
[[ "$output" != "$stage_dir/"* ]] || { echo 'Output must be outside the staged payload.' >&2; exit 2; }
# Reject user data, secret or backup files even if someone reused a dirty stage.
if find "$stage_dir/web" \( -type l -o -iname '*.sqlite*' -o -iname '*.db*' -o -iname '*.sql' -o -iname '*.bak' -o -iname '*.zip' -o -iname '*.env*' -o -iname '*.log' \) -print -quit | grep -q .; then
  echo 'The staged web directory contains an unexpected data file or symlink.' >&2; exit 2
fi
"${MAKENSIS:-makensis}" -V3 -WX "-DAPP_VERSION=$version" "-DSTAGE_DIR=$stage_dir" "-DOUTPUT_EXE=$output" "${mode[@]}" "$script_dir/GooseDesk.nsi"
echo "Built $output"

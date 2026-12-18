#!/usr/bin/env bash
# Sign one Windows installer manifest for the separate public downloads channel.
set -euo pipefail
version="${1:?Usage: scripts/sign-update.sh VERSION WINDOWS_SETUP ED25519_PRIVATE_KEY}"
setup="${2:?A built Windows setup file is required}"
key="${3:?Provide the private key path outside the source repository}"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Expected a stable three-part version" >&2; exit 2; }
expected="GooseDesk-Setup-${version}-windows-x64.exe"
[[ "$(basename "$setup")" == "$expected" ]] || { echo "Unexpected setup filename" >&2; exit 2; }
test -f "$setup"
test -f "$key"
dest="$(cd "$(dirname "$setup")" && pwd -P)"
digest="$(sha256sum "$setup" | cut -d ' ' -f 1)"
printf '{"version":"%s","file":"%s","sha256":"%s"}\n' "$version" "$expected" "$digest" > "$dest/update.json"
openssl pkeyutl -sign -rawin -inkey "$key" -in "$dest/update.json" -out "$dest/update.sig"
test "$(wc -c < "$dest/update.sig")" -eq 64
public="$(mktemp)"
trap 'rm -f "$public"' EXIT
openssl pkey -in "$key" -pubout -out "$public"
openssl pkeyutl -verify -rawin -pubin -inkey "$public" -in "$dest/update.json" -sigfile "$dest/update.sig"

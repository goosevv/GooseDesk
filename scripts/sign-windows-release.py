#!/usr/bin/env python3
"""GooseDesk Windows signing on the maintainer's Windows profile.

Only the public pin and release artifacts go to GitHub. The private PEM is
encrypted; its random passphrase is protected under this Windows user by DPAPI.
Run init once. Sign only the exact candidate named by the reviewed build proof.
"""
import argparse
import ctypes
import ctypes.wintypes as wt
import hashlib
import json
import os
from pathlib import Path
import re
import secrets
import shutil
import subprocess
import tempfile


class Blob(ctypes.Structure):
    _fields_ = [("size", wt.DWORD), ("bytes", ctypes.POINTER(ctypes.c_ubyte))]


def dpapi(payload, protect):
    source = (ctypes.c_ubyte * len(payload)).from_buffer_copy(payload)
    inp = Blob(len(payload), source)
    out = Blob()
    crypt = ctypes.WinDLL("crypt32", use_last_error=True)
    call = crypt.CryptProtectData if protect else crypt.CryptUnprotectData
    call.argtypes = [ctypes.POINTER(Blob), ctypes.c_void_p, ctypes.c_void_p,
                     ctypes.c_void_p, ctypes.c_void_p, wt.DWORD, ctypes.POINTER(Blob)]
    call.restype = wt.BOOL
    if not call(ctypes.byref(inp), None, None, None, None, 1, ctypes.byref(out)):
        raise ctypes.WinError(ctypes.get_last_error())
    free = ctypes.WinDLL("kernel32").LocalFree
    free.argtypes = [ctypes.c_void_p]
    free.restype = ctypes.c_void_p
    try:
        return ctypes.string_at(out.bytes, out.size)
    finally:
        free(out.bytes)


def run(ssl, args, password=None):
    proc = subprocess.run(
        [str(ssl), *map(str, args)], input=None if password is None else password + b"\n",
        capture_output=True, timeout=30, check=False,
    )
    if proc.returncode:
        # Never print a subprocess stream that could contain signing inputs.
        raise RuntimeError(f"OpenSSL {args[0]} failed (exit {proc.returncode})")
    return proc.stdout


def pub_der(ssl, key, password):
    public = run(ssl, ["pkey", "-in", key, "-passin", "stdin", "-pubout", "-outform", "DER"], password)
    prefix = bytes.fromhex("302a300506032b6570032100")
    if len(public) != 44 or not public.startswith(prefix):
        raise ValueError("Expected an Ed25519 public key")
    return public


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--openssl", type=Path, required=True)
    p.add_argument("--vault", type=Path, default=Path(os.environ.get("LOCALAPPDATA", ".")) / "GooseDeskReleaseSigner" / "windows-v2")
    sub = p.add_subparsers(dest="action", required=True)
    sub.add_parser("init")
    sub.add_parser("public")
    s = sub.add_parser("sign")
    s.add_argument("--installer", type=Path, required=True)
    s.add_argument("--proof", type=Path, required=True)
    s.add_argument("--expected-source", required=True)
    s.add_argument("--expected-pin", required=True)
    s.add_argument("--out", type=Path, required=True)
    a = p.parse_args()
    if os.name != "nt" or not a.openssl.is_file():
        raise SystemExit("Use the approved Windows signing profile and an installed OpenSSL")
    vault = a.vault.resolve()
    try:
        vault.relative_to(Path(os.environ["LOCALAPPDATA"]).resolve())
    except ValueError as exc:
        raise SystemExit("Signing material must stay outside repositories under LOCALAPPDATA") from exc
    key = vault / "encrypted-ed25519.pem"
    wrapped = vault / "passphrase.dpapi"
    if a.action == "init":
        vault.mkdir(parents=True, exist_ok=False)
        password = secrets.token_hex(32).encode("ascii")
        run(a.openssl, ["genpkey", "-algorithm", "ED25519", "-aes-256-cbc", "-pass", "stdin", "-out", key], password)
        wrapped.write_bytes(dpapi(password, True))
    else:
        password = dpapi(wrapped.read_bytes(), False)
    public = pub_der(a.openssl, key, password)
    if a.action != "sign":
        print(public[-32:].hex())
        return

    if public[-32:].hex() != a.expected_pin:
        raise SystemExit("Signer does not match the application's public key")
    proof = json.loads(a.proof.read_text(encoding="utf-8-sig"))
    version = proof["version"]
    match = re.fullmatch(r"(0|[1-9][0-9]{0,4})\.(0|[1-9][0-9]{0,4})\.(0|[1-9][0-9]{0,4})", version)
    if not match or any(int(n) > 65535 for n in match.groups()):
        raise SystemExit("Unexpected stable version")
    expected = f"GooseDesk-Setup-{version}-windows-x64.exe"
    if not re.fullmatch("[0-9a-f]{40}", a.expected_source) or proof["source_sha"] != a.expected_source or proof["file"] != expected or a.installer.name != expected:
        raise SystemExit("Build proof does not match the reviewed source or installer")
    with a.installer.open("rb") as f:
        checksum = hashlib.file_digest(f, "sha256").hexdigest()
    if checksum != proof["sha256"] or not 0 < a.installer.stat().st_size <= 64 * 1024 * 1024:
        raise SystemExit("Installer does not match the reviewed artifact")

    with tempfile.TemporaryDirectory() as temporary:
        tmp = Path(temporary)
        manifest = tmp / "update.json"
        sig = tmp / "update.sig"
        der = tmp / "public.der"
        der.write_bytes(public)
        manifest.write_text(json.dumps({
            "version": version, "file": expected, "sha256": checksum, "size": a.installer.stat().st_size,
        }, separators=(",", ":")), encoding="utf-8")
        run(a.openssl, ["pkeyutl", "-sign", "-rawin", "-inkey", key, "-passin", "stdin", "-in", manifest, "-out", sig], password)
        if sig.stat().st_size != 64:
            raise SystemExit("Unexpected signature length")
        run(a.openssl, ["pkeyutl", "-verify", "-rawin", "-pubin", "-keyform", "DER", "-inkey", der, "-in", manifest, "-sigfile", sig])
        a.out.mkdir(parents=True, exist_ok=False)
        shutil.copyfile(manifest, a.out / manifest.name)
        shutil.copyfile(sig, a.out / sig.name)
        shutil.copyfile(a.installer, a.out / expected)
    print(f"Signed and verified GooseDesk {version}: {checksum}")


if __name__ == "__main__":
    main()

#!/usr/bin/env python3
"""Verify the public GooseDesk release mirror without authentication or writes."""
import argparse
import hashlib
import json
from pathlib import Path
import re
from urllib.request import Request, urlopen

REPOS = ("GooseDesk", "GooseDesk-downloads")
TOKEN = re.compile(r"sha256:[a-f0-9]{64}")
VERSION = re.compile(r"(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)")


def latest(repo, version):
    request = Request(
        f"https://api.github.com/repos/goosevv/{repo}/releases/latest",
        headers={
            "Accept": "application/vnd.github+json",
            "User-Agent": "GooseDesk-release-verification",
            "Cache-Control": "no-cache",
        },
    )
    with urlopen(request, timeout=18) as response:
        release = json.load(response)
    tag = f"v{version}"
    if release["tag_name"] != tag or release["draft"] or release["prerelease"]:
        raise ValueError(f"{repo}: Latest is {release['tag_name']}, expected {tag}")
    assets = {
        f"GooseDesk-Setup-{version}-windows-x64.exe": None,
        "update.json": None,
        "update.sig": 64,
    }
    if sorted(a["name"] for a in release["assets"]) != sorted(assets):
        raise ValueError(f"{repo}: unexpected or incomplete release assets")
    result = {}
    for asset in release["assets"]:
        name, size, digest = asset["name"], asset["size"], asset.get("digest") or ""
        expected_url = f"https://github.com/goosevv/{repo}/releases/download/{tag}/{name}"
        if asset["browser_download_url"] != expected_url:
            raise ValueError(f"{repo}: unexpected URL for {name}")
        if not TOKEN.fullmatch(digest) or size <= 0 or assets[name] not in (None, size):
            raise ValueError(f"{repo}: invalid digest or size for {name}")
        result[name] = (size, digest)
    return result


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("version", help="Expected stable version, for example 0.6.0")
    cli.add_argument("--release-dir", type=Path, help="Also compare local signed files")
    args = cli.parse_args()
    if not VERSION.fullmatch(args.version):
        cli.error("version must have the form X.Y.Z without a v prefix")
    try:
        primary, legacy = (latest(repo, args.version) for repo in REPOS)
        if primary != legacy:
            raise ValueError("primary and legacy release asset hashes or sizes differ")
        if args.release_dir:
            for name, (size, digest) in primary.items():
                data = (args.release_dir / name).read_bytes()
                if len(data) != size or f"sha256:{hashlib.sha256(data).hexdigest()}" != digest:
                    raise ValueError(f"local {name} does not match the published release")
    except (OSError, ValueError, KeyError, TypeError) as error:
        cli.exit(1, f"{error}\n")
    print(f"Both channels: v{args.version} Latest, all three asset hashes match.")


if __name__ == "__main__":
    main()

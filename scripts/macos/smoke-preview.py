"""Test the packaged native application (not cargo run, and no user data)."""
import glob
import os
import plistlib
from pathlib import Path
import socket
import sqlite3
import subprocess as sp
import sys
import tempfile

def run(*args, **kwargs):
    return sp.run(args, check=True, timeout=120, **kwargs)

def main(archive):
    if sys.platform != "darwin":
        raise SystemExit("Run on a real macOS host.")
    with tempfile.TemporaryDirectory(prefix="goosedesk-macos-check-") as tmp:
        root = Path(tmp)
        run("ditto", "-x", "-k", archive, tmp)
        bundle = root / "GooseDesk.app"
        exe = bundle / "Contents/MacOS/GooseDesk"
        run("codesign", "--verify", "--strict", str(bundle))
        run("xcrun", "lipo", str(exe), "-verify_arch", "arm64", "x86_64")
        with (bundle / "Contents/Info.plist").open("rb") as f:
            info = plistlib.load(f)
        assert info["CFBundleExecutable"] == exe.name
        db = root / "profile" / "workspace.sqlite"
        env = {**os.environ, "GOOSEDESK_DB_PATH": str(db), "GOOSEDESK_SEED_DEMO": "1"}
        for i in range(2):
            p = run(str(exe), "--check-ui", env=env, cwd=tmp, text=True, capture_output=True)
            if "WKWebView rendered the project workspace" not in p.stdout:
                raise RuntimeError(f"WebView did not acknowledge UI on launch {i+1}: {p}")
            assert "Native Codex and Claude draft reviewers rendered and closed" in p.stdout, p
            assert not (db.parent / "desktop-bindings.json").exists()
            with sqlite3.connect(db) as conn:
                assert conn.execute("PRAGMA integrity_check").fetchone() == ("ok",)
                if i == 0:
                    conn.execute("CREATE TABLE preview_qa_marker(value TEXT)")
                    conn.execute("INSERT INTO preview_qa_marker VALUES ('kept')")
                else:
                    assert conn.execute("SELECT value FROM preview_qa_marker").fetchone() == ("kept",)
            with socket.socket() as listener:
                listener.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
                listener.bind(("127.0.0.1", 4320))
        print("PASS: signed bundle, both slices, real WKWebView map and both reviewers twice, SQLite preserved, port released")
if __name__ == "__main__":
    main(sys.argv[1])

"""Exercise the real .deb launcher bundle under a disposable Linux profile."""
import json
import os
from pathlib import Path
import socket
import sqlite3
import subprocess
import sys
import tempfile

MARKER = "Linux preview smoke: сохранено"

def run(*args, **kwargs):
    try:
        return subprocess.run(args, check=True, timeout=120, **kwargs)
    except (subprocess.CalledProcessError, subprocess.TimeoutExpired) as exc:
        for stream in ("stdout", "stderr"):
            message = getattr(exc, stream, None)
            if message:
                print(f"{stream}: {message}", file=sys.stderr)
        raise

def assert_port_released():
    with socket.socket() as listener:
        listener.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        listener.bind(("127.0.0.1", 4321))

def main(deb):
    assert sys.platform == "linux"
    if not (os.environ.get("DISPLAY") or os.environ.get("WAYLAND_DISPLAY")):
        raise SystemExit("Run in a desktop session or under Xvfb.")
    # Check control metadata in addition to extracting without admin permissions.
    assert run("dpkg-deb", "-f", deb, "Architecture", capture_output=True, text=True).stdout.strip() == "amd64"
    with tempfile.TemporaryDirectory(prefix="goosedesk-linux-preview-") as tmp:
        root = Path(tmp)
        run("dpkg-deb", "-x", deb, tmp)
        exe = root / "usr/bin/goosedesk"
        entry = root / "usr/share/applications/io.github.goosevv.goosedesk.desktop"
        run("desktop-file-validate", str(entry))
        assert (root / "usr/share/icons/hicolor/256x256/apps/io.github.goosevv.goosedesk.png").is_file()
        env = dict(os.environ)
        env.pop("GOOSEDESK_DB_PATH", None)
        profile = root / "profile"
        for key, relative in {
            "HOME": "home", "XDG_CONFIG_HOME": "config", "XDG_DATA_HOME": "data",
            "XDG_CACHE_HOME": "cache", "XDG_RUNTIME_DIR": "runtime",
        }.items():
            directory = profile / relative
            directory.mkdir(parents=True, mode=0o700)
            env[key] = str(directory)
        env["GOOSEDESK_SEED_DEMO"] = "1"
        db = Path(env["XDG_DATA_HOME"]) / "GooseDesk/workspace.sqlite"
        for launch in (1, 2):
            p = run(str(exe), "--check-ui", env=env, cwd=tmp, capture_output=True, text=True)
            assert "WebKitGTK rendered the project workspace" in p.stdout, p
            assert "Native Codex and Claude draft reviewers rendered and closed" in p.stdout, p
            assert not (db.parent / "desktop-bindings.json").exists()
            assert db.is_file() and db.stat().st_mode & 0o777 == 0o600
            with sqlite3.connect(db) as conn:
                assert conn.execute("PRAGMA integrity_check").fetchone() == ("ok",)
                state = json.loads(conn.execute("SELECT snapshot FROM workspace WHERE singleton=1").fetchone()[0])
                assert state["projects"]
                if launch == 1:
                    state["projects"][0]["title"] = MARKER
                    conn.execute("UPDATE workspace SET snapshot=? WHERE singleton=1", (json.dumps(state),))
                else:
                    assert state["projects"][0]["title"] == MARKER
            assert_port_released()
        print("PASS: packaged Linux executable, native WebKitGTK map and both reviewers twice, XDG SQLite persisted, port released")

if __name__ == "__main__":
    main(sys.argv[1])

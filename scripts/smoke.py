"""Run against an isolated, loopback GooseDesk process and temporary SQLite file."""
import argparse
import json
import os
import socket
import subprocess
import tempfile
import time
import urllib.error
import urllib.request
from pathlib import Path

args = argparse.ArgumentParser()
args.add_argument("binary", type=Path)
args.add_argument("web", type=Path)
cfg = args.parse_args()
bin_file = cfg.binary.resolve()
web_dir = cfg.web.resolve()

with socket.socket() as sock:
    sock.bind(("127.0.0.1", 0))
    port = sock.getsockname()[1]
url = f"http://127.0.0.1:{port}"

def request(path, method="GET", data=None, extra=None, expect=None):
    headers = dict(extra or {})
    if data is not None:
        data = json.dumps(data, ensure_ascii=False).encode()
        headers["Content-Type"] = "application/json"
    req = urllib.request.Request(url + path, data, headers, method=method)
    try:
        result = urllib.request.urlopen(req, timeout=3)
    except urllib.error.HTTPError as exc:
        if expect is not None and exc.code in expect:
            return exc.code
        raise AssertionError(f"{method} {path}: {exc.code} {exc.read().decode(errors='replace')}") from exc
    with result:
        payload = result.read().decode()
        assert expect is None, (path, f"expected error {expect}, got {result.status}")
        return json.loads(payload) if "application/json" in result.headers.get("Content-Type", "") else payload

def start(db):
    env = dict(os.environ, GOOSEDESK_PORT=str(port), GOOSEDESK_DB_PATH=str(db), GOOSEDESK_WEB_DIR=str(web_dir))
    p = subprocess.Popen([str(bin_file)], env=env, cwd=web_dir.parent)
    for _ in range(100):
        if p.poll() is not None:
            raise RuntimeError(f"server stopped ({p.returncode})")
        try:
            request("/api/workspace")
            return p
        except (OSError, AssertionError):
            time.sleep(0.05)
    p.terminate()
    raise RuntimeError(f"server did not bind to {url}")

def stop(p):
    p.terminate()
    p.wait(timeout=5)

def node(id_, title, parent=None):
    return dict(id=id_, title=title, parent_id=parent, kind="task", status="todo", notes="", next_step="")

def tasks(ws):
    return ws["projects"][0]["trees"][0]["nodes"]

def operation(base, *ops):
    return dict(base_revision=base["revision"], project_id="project-smoke", tree_id="tree-smoke", operations=list(ops))

with tempfile.TemporaryDirectory(prefix="goosedesk-test-") as tmp:
    db = Path(tmp)/"smoke.sqlite"
    p = start(db)
    try:
        assert "GooseDesk" in request("/")
        base = request("/api/workspace")
        base["projects"] = [dict(id="project-smoke", title="Пример", trees=[
            dict(id="tree-smoke", title="Реліз", nodes=[node("parent", "Дерево"), node("child", "Тест", "parent")])
        ])]
        saved = request("/api/workspace", "PUT", base)
        assert saved["revision"] > base["revision"]
        query = "?project_id=project-smoke&tree_id=tree-smoke"
        assert "Реліз" in request("/api/export"+query+"&format=markdown")
        assert "base_revision" in request("/api/export"+query+"&format=prompt")
        request("/api/baseline"+query, "POST")
        good = operation(saved, dict(op="update", id="child", title="Готово"), dict(op="add", parent_id="parent", title="A fresh branch"))
        preview = request("/api/patch/preview", "POST", good)
        assert "child" in preview["affected_node_ids"]
        assert any(line.startswith("Rename") for line in preview["changes_en"])
        assert any(line.startswith("Перейменувати") for line in preview["changes_uk"])
        assert "A fresh branch" in {n["title"] for n in tasks(preview["workspace"])}
        assert request("/api/workspace") == saved, "preview wrote the database"
        cyclic = operation(saved, dict(op="move", id="parent", parent_id="child"))
        request("/api/patch/preview", "POST", cyclic, expect=(400, 422))
        applied = request("/api/patch/apply", "POST", good)
        assert tasks(preview["workspace"]) == tasks(applied)
        assert "Готово" in request("/api/export"+query+"&format=changes")
        request("/api/patch/apply", "POST", good, expect=(400, 409, 422))
        request(f"/api/undo?base_revision={saved['revision']}", "POST", expect=(409,))
        undone = request(f"/api/undo?base_revision={applied['revision']}", "POST")
        assert undone["revision"] > applied["revision"]
        assert tasks(undone) == tasks(saved)
        request("/api/workspace", extra={"Host":"bad.invalid"}, expect=(400, 403, 421))
        request("/api/workspace", "PUT", undone, {"Origin":"https://bad.invalid"}, expect=(400, 403, 421))
    finally:
        stop(p)
    p = start(db)
    try:
        assert request("/api/workspace") == undone
    finally:
        stop(p)
print("Pass: real assets, persistence, Markdown/prompt/changes, patch preview/apply/undo, invalid request rejection.")

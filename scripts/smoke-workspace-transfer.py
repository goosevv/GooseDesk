"""Exercise transfer and restart recovery through an actual loopback server and disposable SQLite."""

from contextlib import contextmanager
import copy
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
from urllib.error import HTTPError
from urllib.request import Request, urlopen

LIMIT = 8 * 1024 * 1024


@contextmanager
def server(binary, db, web):
    env = {
        **os.environ,
        "GOOSEDESK_DB_PATH": str(db),
        "GOOSEDESK_WEB_DIR": str(web),
        "GOOSEDESK_PORT": "0",
        "GOOSEDESK_SEED_DEMO": "0",
    }
    proc = subprocess.Popen([str(binary)], env=env, stdout=subprocess.PIPE, text=True)
    try:
        url = proc.stdout.readline().strip().split()[-1]
        assert url.startswith("http://127.0.0.1:"), url

        def call(path, data=None, *, method=None, status=200, headers=None, raw=None):
            assert raw is None or data is None
            payload = raw if raw is not None else json.dumps(data, ensure_ascii=False).encode() if data is not None else None
            request = Request(url + path, payload, {"Content-Type": "application/json", **(headers or {})}, method=method)
            try:
                response = urlopen(request, timeout=5)
            except HTTPError as error:
                response = error
            with response:
                body = response.read()
                assert response.status == status, (path, response.status, status, body[:500])
                return json.loads(body) if response.headers["Content-Type"].startswith("application/json") else body.decode()

        yield call
    finally:
        proc.terminate()
        proc.wait(timeout=5)
        proc.stdout.close()


def fixture(title, note):
    # Same stable IDs on both devices to ensure history is never misattached.
    return {"revision": 0, "projects": [{"id": "project-a", "title": title, "trees": [
        {"id": "tree-a", "title": "Дерево", "nodes": [
            {"id": "root", "parent_id": None, "title": "Вузол", "kind": "milestone", "status": "doing",
             "notes": note, "next_step": "Підтвердити", "comments": [{"id": "comment-1", "text": "Коментар"}]},
            {"id": "child", "parent_id": "root", "title": "子", "kind": "task", "status": "frozen"},
        ]},
    ]}]}


def main(binary):
    with tempfile.TemporaryDirectory(prefix="goosedesk-transfer-") as root:
        root = Path(root)
        (root / "index.html").write_text("<!doctype html><title>Transfer API fixture</title>")
        source, dest = root / "source.sqlite", root / "dest.sqlite"
        route = "/api/transfer/"
        ws = "/api/workspace"
        scope = {"project_id": "project-a", "tree_id": "tree-a"}
        position = {"tree_id": "tree-a", "node_id": "root", "x": 314, "y": -271}
        previous_position = {**position, "x": 16}
        with server(binary, source, root) as a:
            original = a(ws, fixture("План сайту", "Вміст з ноутбука"), method="PUT")
            bundle = a(route + "export", {"base_revision": original["revision"], "positions": [position]})
            assert set(bundle) == {"version", "format", "projects", "positions"}
            assert bundle["version"] == 1 and bundle["format"] == "goosedesk-workspace"
            assert bundle["projects"] == original["projects"] and bundle["positions"] == [position]
        # A completely empty destination keeps the exact bundles and revision order.
        with server(binary, root / "empty.sqlite", root) as a:
            prior = a(ws)
            counts = a(route + "preview", bundle)
            assert counts["current"]["projects"] == 0
            assert counts["incoming"]["project_names"] == ["План сайту"]
            assert counts["incoming"]["comments"] == 1
            assert a(ws) == prior and not a(route + "recovery")["available"]
            result = a(route + "import", {"base_revision": counts["base_revision"], "bundle": bundle})
            assert result["workspace"]["projects"] == original["projects"]
            assert result["positions"] == [position]
        with server(binary, dest, root) as a:
            baseline = a(ws, fixture("Чужа карта", "Первоначальный текст"), method="PUT")
            a("/api/baseline?project_id=project-a&tree_id=tree-a", {}, method="POST")
            before = a("/api/patch/apply", {
                "base_revision": baseline["revision"], **scope, "scope_node_id": "root",
                "operations": [{"op": "update", "id": "root", "notes": "Приватна локальна правка"}],
            })
            saved_cp = a("/api/checkpoints?project_id=project-a&tree_id=tree-a")
            assert len(saved_cp["checkpoints"]) == 1
            preview = a(route + "preview", bundle)
            assert preview["current"]["project_names"] == ["Чужа карта"]
            assert preview["base_revision"] == before["revision"]
            confirm = {"base_revision": preview["base_revision"], "bundle": bundle, "current_positions": [previous_position]}
            a(route + "preview", {**bundle, "version": 2}, status=422)
            a(route + "preview", {**bundle, "device_path": "not portable"}, status=422)
            a(route + "preview", {**bundle, "positions": [position, position]}, status=422)
            a(route + "preview", {**bundle, "positions": [{**position, "x": 32_001}]}, status=422)
            a(route + "preview", {**bundle, "positions": [{**position, "node_id": "other-node"}]}, status=422)
            malformed = copy.deepcopy(bundle)
            malformed["projects"][0]["trees"][0]["nodes"][0]["parent_id"] = "child"
            a(route + "import", {**confirm, "bundle": malformed}, status=422)
            a(route + "import", {**confirm, "base_revision": 0}, status=409)
            a(route + "import", confirm, headers={"Origin": "https://cross-origin.invalid"}, status=403)
            a(route + "import", confirm, headers={"Content-Type": "text/plain"}, status=415)
            a(route + "preview", raw=b" " * LIMIT + b"{}", status=413)
            a(route + "import", raw=b" " * (10 * 1024 * 1024) + b"{}", status=413)
            assert a(ws) == before and a("/api/checkpoints?project_id=project-a&tree_id=tree-a") == saved_cp
            assert not a(route + "recovery")["available"]
            # An allowed import wrapper may exceed the individual file cap.
            raw = b" " * LIMIT + json.dumps(confirm).encode()
            imported = a(route + "import", raw=raw)
            assert imported["workspace"]["revision"] == before["revision"] + 1
            assert imported["workspace"]["projects"] == original["projects"]
            assert imported["positions"] == [position]
            assert a("/api/checkpoints?project_id=project-a&tree_id=tree-a")["checkpoints"] == []
            assert a(route + "recovery") == imported["recovery"]
            assert a(route + "recovery")["counts"]["project_names"] == ["Чужа карта"]
        with server(binary, dest, root) as a:
            assert a(ws) == imported["workspace"]
            assert a(route + "recovery") == imported["recovery"]
            rev = imported["workspace"]["revision"]
            a(route + "recover", {"base_revision": rev - 1}, status=409)
            restored = a(route + "recover", {"base_revision": rev, "current_positions": [position]})
            assert restored["workspace"]["revision"] == rev + 1
            assert restored["workspace"]["projects"] == before["projects"]
            assert restored["positions"] == [previous_position]
            assert a("/api/checkpoints?project_id=project-a&tree_id=tree-a") == saved_cp
            changes = a("/api/export?project_id=project-a&tree_id=tree-a&format=changes")
            assert "Приватна локальна правка" in json.dumps(changes, ensure_ascii=False)
            replay = a(route + "recover", {
                "base_revision": restored["workspace"]["revision"],
                "current_positions": [previous_position],
            })
            assert replay["workspace"]["projects"] == imported["workspace"]["projects"]
            assert replay["positions"] == [position]
    print("PASS portable Unicode workspace, typed offsets, bounded file/envelope, read-only preview, guards, conflict, persistent recovery and history swap")


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve())

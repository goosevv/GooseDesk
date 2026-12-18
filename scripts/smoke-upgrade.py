"""GooseDesk 0.1.0 to native runtime upgrade regression on disposable data only."""
import argparse
import copy
import json
import os
import socket
import sqlite3
import subprocess
import tempfile
import urllib.request as req
from pathlib import Path

p=argparse.ArgumentParser()
p.add_argument("previous", type=Path)
p.add_argument("candidate", type=Path)
p.add_argument("web", type=Path)
o=p.parse_args()

def confirm(ok, detail):
    assert ok, detail
    print("PASS", detail)

def node(i, parent=None):
    return dict(id=f"imported-{i}",title=f"Старий рівень {i}",parent_id=parent,kind="task",status="todo",notes="",next_step="")

with tempfile.TemporaryDirectory(prefix="goosedesk-native-fixture-") as d:
    # Use the default resolved profile path (not a GOOSEDESK_DB_PATH override), including spaces and Cyrillic.
    xdg=Path(d)/"Профіль користувача"
    db=xdg/"GooseDesk"/"workspace.sqlite"
    env={**os.environ,"XDG_DATA_HOME":str(xdg),"GOOSEDESK_PORT":"0","GOOSEDESK_WEB_DIR":str(o.web.resolve()),"GOOSEDESK_SEED_DEMO":"0"}
    env.pop("GOOSEDESK_DB_PATH",None)

    def start(path):
        svc=subprocess.Popen([str(path.resolve())],env=env,stdout=subprocess.PIPE,text=True)
        line=svc.stdout.readline().strip()
        assert "http://127.0.0.1:" in line,line
        return svc,line.split()[-1]

    def http(url,path,data=None,method=None):
        body=None if data is None else json.dumps(data,ensure_ascii=False).encode("utf8")
        with req.urlopen(req.Request(url+path,body,method=method,headers={"Content-Type":"application/json"}),timeout=5) as r:
            val=r.read()
            return json.loads(val) if r.headers.get_content_type()=="application/json" else val

    def stop(p):
        p.terminate();p.wait(timeout=8)

    def workspace(url):
        return http(url,"/api/workspace")

    def checkpoints(url):
        return http(url,"/api/checkpoints?project_id=legacy-p&tree_id=legacy-t")["checkpoints"]

    def integrity():
        with sqlite3.connect(f"{db.resolve().as_uri()}?mode=ro",uri=True) as conn:
            return conn.execute("PRAGMA integrity_check").fetchone()[0]

    old,url=start(o.previous)
    try:
        nodes=[node(i,f"imported-{i-1}" if i else None) for i in range(66)]
        nodes[-1]["next_step"]="Перевірити на Windows"
        fixture=dict(id="legacy-p",title="Проєкт 0.1.0",trees=[dict(id="legacy-t",title="Стара карта",nodes=nodes)])
        w=http(url,"/api/workspace",{"revision":0,"projects":[fixture]},"PUT")
        older=dict(base_revision=w["revision"],project_id="legacy-p",tree_id="legacy-t",scope_node_id="imported-63",operations=[dict(op="update",id="imported-65",status="doing",notes="Імпортовано зі старої версії")])
        expected=http(url,"/api/patch/apply",older,"POST")
        cp,=checkpoints(url)
        confirm(db.is_file(),"0.1.0 CLI created the default workspace.sqlite")
    finally:
        stop(old)
    confirm(integrity()=="ok","0.1.0 SQLite is valid")
    before_names={x.name for x in db.parent.iterdir()}
    new,url=start(o.candidate)
    try:
        confirm(workspace(url)==expected,"candidate reuses original v0.1.0 DB at the default data path, all 66 nodes and statuses intact")
        confirm(checkpoints(url)==[cp],"candidate keeps existing restore point and revision")
        after=copy.deepcopy(expected)
        after["projects"][0]["trees"][0]["nodes"][-1]["notes"]+=" / new runtime"
        saved=http(url,"/api/workspace",after,"PUT")
        confirm(saved["revision"]==expected["revision"]+1,"candidate can save edits into existing workspace")
        checkpoint_preview=http(url,"/api/checkpoints/preview",dict(checkpoint_id=cp["id"],base_revision=saved["revision"]),"POST")
        confirm(workspace(url)==saved and checkpoint_preview["workspace"]["projects"][0]["trees"][0]["nodes"][-1]["status"]=="todo","old restore point remains functional with preview-only semantics")
    finally:
        stop(new)
    confirm(integrity()=="ok","upgraded SQLite is valid after stopping")
    confirm({x.name for x in db.parent.iterdir()}==before_names,"no duplicate profile database created")
    restarted,url=start(o.candidate)
    try:
        confirm(workspace(url)==saved and checkpoints(url)==[cp],"changes and checkpoint survive restart of upgraded runtime")
    finally:
        stop(restarted)

    # An occupied listener must fail without silently selecting another origin or touching this DB.
    with socket.socket() as busy:
        busy.bind(("127.0.0.1",0))
        busy.listen()
        clashed=subprocess.run([str(o.candidate.resolve())],env={**env,"GOOSEDESK_PORT":str(busy.getsockname()[1])},text=True,capture_output=True,timeout=5)
        confirm(clashed.returncode!=0 and "http://" not in clashed.stdout,"shared runtime fails cleanly if requested loopback port is occupied")
    # Developer builds before the release used the other suffix; preserve them without promotion.
    legacy_cli=db.with_suffix(".sqlite3")
    db.rename(legacy_cli)
    if o.candidate.resolve()!=o.previous.resolve():
        cli,url=start(o.candidate)
        try:
            confirm(workspace(url)==saved and not db.exists(),"old .sqlite3 alone is reused; no second database is created")
        finally:
            stop(cli)

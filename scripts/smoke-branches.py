"""GooseDesk expansion QA; loopback native binary with disposable SQLite."""
import copy, json, os, subprocess, sys, tempfile, urllib.error, urllib.parse, urllib.request
from pathlib import Path

def test(binary, web, mode):
    with tempfile.TemporaryDirectory(prefix="goosedesk-next-qa-") as d:
        env = {**os.environ, "GOOSEDESK_DB_PATH": d+"/test.sqlite", "GOOSEDESK_WEB_DIR":str(web), "GOOSEDESK_PORT":"0", "GOOSEDESK_SEED_DEMO":"0"}
        def start():
            p=subprocess.Popen([str(binary)],env=env,stdout=subprocess.PIPE,text=True)
            line=p.stdout.readline().strip()
            assert "http://127.0.0.1:" in line, line
            return p,line.split()[-1]
        p,url = start()
        def call(path, data=None, method=None, status=(200,)):
            req=urllib.request.Request(url+path, None if data is None else json.dumps(data).encode(), headers={"Content-Type":"application/json"}, method=method)
            try:
                result=urllib.request.urlopen(req,timeout=4)
            except urllib.error.HTTPError as e:
                result=e
            with result:
                msg=result.read().decode()
                assert result.status in status, (method, path, result.status, msg)
                return json.loads(msg) if "application/json" in result.headers.get("Content-Type","") else msg
        def ck(v, label):
            assert v,label
            print("PASS",label)
        def get():
            return call("/api/workspace")
        def n(id,title,parent_id=None):
            return dict(id=id,title=title,parent_id=parent_id,kind="task",status="todo",notes="",next_step="")
        def tree(ws,index=0):
            return ws["projects"][index]["trees"][0]
        def nodes(ws,index=0):
            return {n["id"]:n for n in tree(ws,index)["nodes"]}
        def edit(ws,id,**kv):
            w=copy.deepcopy(ws)
            nodes(w)[id].update(kv)
            return call("/api/workspace",w,"PUT")
        def exports(fmt, branch=None):
            return call("/api/export?"+urllib.parse.urlencode(dict(project_id="a",tree_id="at",format=fmt,**({"scope_node_id":branch} if branch else {}))))
        def patch(ws, ops, scope="focus", action="preview", status=(200,)):
            return call("/api/patch/"+action, dict(base_revision=ws["revision"],project_id="a",tree_id="at",scope_node_id=scope,operations=ops),status=status)
        def cps(project="a", tree="at"):
            return call(f"/api/checkpoints?project_id={project}&tree_id={tree}")["checkpoints"]
        def restore(ws, cp, action="preview", status=(200,)):
            return call("/api/checkpoints/"+action,dict(checkpoint_id=cp,base_revision=ws["revision"]),status=status)
        def localized(pre):
            keys=("changes","changes_uk","changes_en")
            vals=[pre[x] for x in keys]
            return all(isinstance(x,list) and x for x in vals) and len(set(map(tuple,vals)))==3
        try:
            base=call("/api/workspace",{"revision":0,"projects":[
                dict(id="a",title="First",trees=[dict(id="at",title="Plan A",nodes=[n("root","Root"),n("focus","Selected branch","root"),n("original","Original child","focus"),n("side","Sibling private note","root"),n("side-child","Other deep detail","side")])]),
                dict(id="b",title="Second",trees=[dict(id="bt",title="Plan B",nodes=[n("other","Independent project task")])])
            ]},"PUT")
            if mode == "baseline":
                ck("Sibling private note" in exports("markdown"),"normal export baseline")
                ck(get()==base,"valid fixture")
                return
            branch=exports("markdown","focus")
            ck("Selected branch" in branch and "Original child" in branch,"branch Markdown includes selected root and descendant")
            ck(all(s not in branch for s in ("Sibling private note","Other deep detail","Independent project task")),"branch Markdown omits unrelated tasks")
            prompt=exports("prompt","focus")
            ck("scope_node_id" in prompt and "new:" in prompt and "Original child" in prompt and "Sibling private note" not in prompt,"scoped prompt includes branch and alias protocol, not unrelated tasks")
            ops=[
                dict(op="update",id="original",status="doing"),
                dict(op="add",title="Milestone A",parent_id="focus",kind="milestone",client_id="new:milestone"),
                dict(op="add",title="Chained task",parent_id="new:milestone",client_id="new:task"),
                dict(op="update",id="new:task",notes="Created then edited in one patch"),
                dict(op="move",id="original",parent_id="new:milestone"),
            ]
            bad=(400,403,404,409,422)
            patch(base,[dict(op="update",id="side",title="must remain unchanged")],status=bad)
            patch(base,[dict(op="move",id="original",parent_id="side")],status=bad)
            patch(base,[dict(op="add",title="wrong parent",parent_id="side")],status=bad)
            patch(base,[dict(op="add",title="unknown alias",parent_id="new:missing")],status=bad)
            patch(base,[dict(op="add",title="invalid blank alias",parent_id="focus",client_id="new:")],status=bad)
            patch(base,[dict(op="add",title="duplicate alias one",parent_id="focus",client_id="new:dupe"),dict(op="add",title="duplicate alias two",parent_id="focus",client_id="new:dupe")],status=bad)
            ck(get()==base and not cps(),"rejected scope/alias input creates no changes or checkpoint")
            pre=patch(base,ops)
            focus=nodes(pre["workspace"])
            mid=next(id for id,n in focus.items() if n["title"]=="Milestone A")
            kid=next(id for id,n in focus.items() if n["title"]=="Chained task")
            ck(mid!="new:milestone" and kid!="new:task" and focus[kid]["parent_id"]==mid and focus["original"]["parent_id"]==mid,"temporary aliases resolve within single patch")
            ck(focus[kid]["notes"]=="Created then edited in one patch","temporary alias can be updated before applying")
            ck({mid,kid,"original"}<=set(pre["affected_node_ids"]),"preview marks new and moved nodes")
            ck(localized(pre),"review changes have distinct string lists in RU/UK/EN")
            ck(get()==base and not cps(),"AI preview leaves database and checkpoints untouched")
            done=patch(base,ops,action="apply")
            ck(done["projects"]==pre["workspace"]["projects"],"applied state exactly matches preview")
            row,=cps()
            cp=row["id"]
            ck(row["node_id"]=="focus" and row["revision"]==base["revision"] and row["created_at"],"checkpoint records branch, timestamp, and pre-apply revision")
            ck(not cps("b","bt"),"checkpoints scoped to project and tree")
            p.terminate();p.wait();p,url=start()
            ck(cps()==[row] and get()==done,"checkpoint and workspace persist after restart")
            later=edit(done,"side",title="Independent subsequent edit")
            restore(done,cp,status=(409,))
            restore(done,cp,action="restore",status=(409,))
            ck(get()==later,"stale checkpoint preview and restore have no side effects")
            rp=restore(later,cp)
            ck(get()==later and len(cps())==1,"checkpoint preview only, no state or history writes")
            ns=nodes(rp["workspace"])
            ck(ns["side"]["title"]=="Independent subsequent edit" and ns["side-child"]==nodes(base)["side-child"],"restore preview preserves edits to sibling branch")
            ck(ns["original"]==nodes(base)["original"] and set(ns)==set(nodes(base)),"restore preview restores prior content and drops only newly introduced branch descendants")
            ck(rp["workspace"]["projects"][1]==base["projects"][1],"restore preview preserves another project")
            ck(localized(rp),"restore explanations distinct in RU/UK/EN")
            rb=restore(later,cp,action="restore")
            ck(rb["projects"]==rp["workspace"]["projects"],"restore exactly matches preview")
            call(f"/api/undo?base_revision={later['revision']}",method="POST",status=(409,))
            ck(get()==rb,"stale undo cannot erase newer writes")
            un=call(f"/api/undo?base_revision={rb['revision']}",method="POST")
            ck(un["projects"]==later["projects"],"undo of restore brings back the complete previous workspace")
        finally:
            p.terminate();p.wait()

if __name__ == "__main__":
    root=Path(sys.argv[1] if len(sys.argv)>1 else "GooseDesk").resolve()
    test(Path(os.environ.get("GOOSEDESK_TEST_EXE", root/"target/debug/goosedesk-server")), root/"crates/ui/dist", sys.argv[2] if len(sys.argv)>2 else "next")

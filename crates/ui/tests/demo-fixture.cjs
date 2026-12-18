// Keep deeply nested QA data out of the first-run product seed.
const assert=require("node:assert/strict");

async function withNestedLanding(request,url,baseline) {
  const workspace=baseline ?? await request.get(url+"/api/workspace").then(r=>r.json());
  const project=workspace.projects.find(p=>p.id==="demo-launch");
  const tree=project.trees.find(t=>t.id==="demo-launch-plan");
  tree.nodes.push({
    id:"qa-landing-mobile",parent_id:"demo-landing",title:"Проверить мобильную версию",
    kind:"task",status:"todo",notes:"",next_step:"Проверить узкий экран"
  });
  const response=await request.put(url+"/api/workspace",{data:workspace});
  assert.equal(response.status(),200,await response.text());
  return (await response.json()).revision;
}

module.exports={withNestedLanding};

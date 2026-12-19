// Real UI and SQLite, always using an isolated synthetic workspace.
const assert=require('node:assert/strict');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const fs=require('node:fs');
const {tmpdir}=require('node:os');
const {join,resolve}=require('node:path');
const {chromium}=require(process.env.GOOSEDESK_TEST_PLAYWRIGHT||'playwright');
const root=resolve(__dirname,'../../..');
const home=fs.mkdtempSync(join(tmpdir(),'goosedesk-template-'));
const exe=process.env.GOOSEDESK_TEST_EXE||join(root,'target/debug',process.platform==='win32'?'goosedesk-server.exe':'goosedesk-server');
const service=spawn(exe,[],{cwd:root,env:{...process.env,GOOSEDESK_PORT:'0',GOOSEDESK_SEED_DEMO:'0',GOOSEDESK_DB_PATH:join(home,'db.sqlite'),
 GOOSEDESK_WEB_DIR:process.env.GOOSEDESK_TEST_WEB||join(root,'crates/ui/dist')},stdio:['ignore','pipe','inherit']});
const n=(id,parent_id,title,fields={})=>({id,parent_id,title,kind:'task',status:'todo',...fields});
const fixture={revision:0,projects:[
 {id:'source',title:'Synthetic source',trees:[{id:'s',title:'Protocol',nodes:[
  n('release',null,'Release',{kind:'milestone',status:'done',comments:[{id:'private',text:'Private comment'}],linked_project_id:'dest'}),
  n('test','release','Regression',{status:'doing',notes:'Repeat the synthetic case'}),n('ship','release','Ship',{status:'frozen'}),n('other',null,'Unrelated')],
  links:[{id:'inner',source_id:'test',target_id:'ship'},{id:'outer',source_id:'other',target_id:'ship'}]}]},
 {id:'dest',title:'Synthetic destination',trees:[{id:'d',title:'New release',nodes:[]}]}
]};
let browser,timer;
(async()=>{
 const line=String((await Promise.race([once(service.stdout,'data'),new Promise((_,reject)=>{timer=setTimeout(()=>reject(Error('Service startup timed out')),8000);service.once('error',reject);service.once('exit',c=>reject(Error('Service exited '+c)));})]))[0]);
 clearTimeout(timer);const url=line.match(/http:\/\/127\.0\.0\.1:\d+/)?.[0];assert.ok(url);
 const ws=()=>fetch(url+'/api/workspace').then(r=>r.json());
 const put=await fetch(url+'/api/workspace',{method:'PUT',headers:{'Content-Type':'application/json'},body:JSON.stringify(fixture)});assert.ok(put.ok);
 const before=await ws();
 let launch={headless:true};
 if(process.env.GOOSEDESK_TEST_CHROMIUM_HELPER){const helper=(await import(process.env.GOOSEDESK_TEST_CHROMIUM_HELPER)).default; launch={...launch,executablePath:await helper.executablePath(),args:helper.args};}
 else if(process.env.GOOSEDESK_TEST_CHROMIUM){launch={...launch,executablePath:process.env.GOOSEDESK_TEST_CHROMIUM,args:['--no-sandbox','--disable-dev-shm-usage']};}
 browser=await chromium.launch(launch);
 const page=await browser.newPage({viewport:{width:1280,height:840}});
 const errors=[];page.on('pageerror',e=>errors.push(e.message));page.setDefaultTimeout(7500);
 await page.goto(url);const visible=id=>page.locator(id);const dialog=page.locator('.template-dialog');
 await visible('#canvas-node-release').click({button:'right'});
 await visible('#node-menu-save-template').click();await visible('#template-name').fill('Release protocol');
 await visible('#template-save').click();await dialog.waitFor({state:'hidden'});
 assert.deepEqual(await ws(),before,'capture must not change the workspace or revision');
 await visible('#project-row-dest').click();
 const focused=id=>page.waitForFunction(id=>document.activeElement?.id===id,id);
 const undo=()=>Promise.all([page.waitForResponse(r=>r.url().includes('/api/undo')&&r.ok()),page.getByRole('button',{name:'Отменить действие',exact:true}).click()]);
 const shelf=async()=>{await visible('#template-shelf').click();await visible('#template-picker option').nth(1).waitFor({state:'attached'});
   await visible('#template-picker').selectOption({index:1});await visible('#template-insert').waitFor();};
 await shelf();assert.deepEqual(await page.locator('.template-preview li').allTextContents(),['Release','Regression','Ship']);
 assert.equal(await visible('#template-destination').inputValue(),'root');
 assert.deepEqual(await ws(),before,'open preview must not change the workspace');
 await page.keyboard.press('Escape');await dialog.waitFor({state:'hidden'});await focused('template-shelf');
 await page.reload();await shelf();
 if(process.env.GOOSEDESK_TEMPLATE_SCREENSHOT){await page.screenshot({path:process.env.GOOSEDESK_TEMPLATE_SCREENSHOT});}
 const holdHistory=route=>route.fulfill({status:503,body:'Fixture: status check unavailable'});
 await page.route('**/api/workspace/undo-state',holdHistory);
 await visible('#template-insert').press('Enter');await dialog.waitFor({state:'hidden'});
 const after=await ws();const tree=after.projects[1].trees[0];assert.equal(after.revision,before.revision+1);
 await focused('canvas-node-'+tree.nodes[0].id);
 assert.equal(tree.nodes.length,3);assert.deepEqual(tree.nodes.map(x=>x.title),['Release','Regression','Ship']);
 assert.ok(tree.nodes.every(x=>!['release','test','ship'].includes(x.id)&&x.status==='todo'&&!x.comments?.length&&!x.linked_project_id));
 assert.equal(tree.nodes[0].parent_id,null);assert.equal(tree.nodes[1].parent_id,tree.nodes[0].id);
 assert.equal(tree.nodes[1].notes,'Repeat the synthetic case');assert.equal(tree.nodes[0].kind,'milestone');
 assert.deepEqual(tree.links.map(x=>[x.source_id,x.target_id]),[[tree.nodes[1].id,tree.nodes[2].id]]);
 assert.deepEqual(after.projects[0],before.projects[0]);
 // A confirmed insertion can be undone without a successful asynchronous availability check.
 try {
   await Promise.all([page.waitForResponse(r=>r.url().includes('/api/undo?')&&r.ok()),page.keyboard.press('Meta+z')]);
 } finally {
   await page.unroute('**/api/workspace/undo-state',holdHistory);
 }
 assert.deepEqual((await ws()).projects,before.projects);
 // A keyboard insertion in the list moves focus to the new card, not selection.
 await visible('#project-row-source').click();
 await page.getByRole('button',{name:'Список',exact:true}).click();
 await visible('#list-node-other').click();
 await shelf();assert.equal(await visible('#template-destination').inputValue(),'node');
 await visible('#template-insert').press('Enter');await dialog.waitFor({state:'hidden'});
 const fromList=(await ws()).projects[0].trees[0].nodes.find(x=>x.parent_id==='other');
 assert.ok(fromList);
 await focused('list-node-'+fromList.id);
 assert.ok(await visible('#list-node-other.selected').isVisible(),'focus must not change the selected card');
 await undo();assert.deepEqual((await ws()).projects,before.projects);
 await shelf();await visible('#template-delete').click();await visible('#template-keep').click();
 await visible('#template-delete').click();await visible('#template-confirm-delete').click();await dialog.getByText('Шаблонов пока нет.',{exact:false}).waitFor();
 assert.equal((await fetch(url+'/api/branch-templates').then(r=>r.json())).length,0);assert.deepEqual(errors,[]);
 console.log('PASS save/reload/preview/cancel/cross-project root insert/Undo/confirmed delete; map and list keyboard focus; stable source, fresh IDs, internal links only.');
})().catch(e=>{console.error(e);process.exitCode=1;}).finally(async()=>{clearTimeout(timer);if(browser)await browser.close();if(service.exitCode===null){const exited=once(service,'exit');service.kill();await exited;}fs.rmSync(home,{recursive:true,force:true});});

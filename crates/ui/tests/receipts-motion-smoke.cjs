// Run against the exact packaged WASM with GOOSEDESK_TEST_WEB and a local server binary.
// Uses a new temporary DB only; screenshots are opt-in and contain fixture data.
const assert=require('node:assert/strict'), fs=require('node:fs'), os=require('node:os'), path=require('node:path');
const {spawn}=require('node:child_process'),{once}=require('node:events');
const {chromium}=require(process.env.GOOSEDESK_TEST_PLAYWRIGHT||'playwright');
(async()=>{const tmp=fs.mkdtempSync(path.join(os.tmpdir(),'goose-receipt-'));
let b,s;try{
 s=spawn(process.env.GOOSEDESK_TEST_EXE,[],{env:{...process.env,GOOSEDESK_PORT:'0',GOOSEDESK_DB_PATH:path.join(tmp,'db.sqlite3'),GOOSEDESK_WEB_DIR:process.env.GOOSEDESK_TEST_WEB,GOOSEDESK_SEED_DEMO:'0'},stdio:['ignore','pipe','inherit']});
 const url=await new Promise((res,rej)=>{s.stdout.on('data',d=>{const m=String(d).match(/http:\/\/127\.0\.0\.1:\d+/);if(m)res(m[0])});s.on('error',rej);s.on('exit',()=>rej(Error('service stopped')))});
 const fixture={revision:0,projects:[{id:'p',title:'Goose studio',trees:[{id:'t',title:'Release plan',nodes:[{id:'review',title:'Review export',parent_id:null,kind:'task',status:'doing',notes:'Verify the Markdown handoff',next_step:'',comments:[]}]}]}]};
 assert.equal((await fetch(url+'/api/workspace',{method:'PUT',headers:{'content-type':'application/json'},body:JSON.stringify(fixture)})).status,200);
 b=await chromium.launch({executablePath:process.env.GOOSEDESK_TEST_CHROMIUM||undefined,args:['--disable-dev-shm-usage','--disable-gpu','--js-flags=--liftoff-only']});const p=await b.newPage({viewport:{width:1340,height:850},acceptDownloads:true});const err=[];p.on('pageerror',e=>err.push(String(e)));p.setDefaultTimeout(12000);
 await p.addInitScript(()=>{localStorage.setItem('goosedesk.lang','en');localStorage.setItem('goosedesk.theme','dark');});await p.goto(url);const card=p.locator('#canvas-node-review');await card.waitFor();
 const mark=p.locator('.appbar-status .status-done-receipt'),arrow=p.locator('.appbar-status .receipt-arrow');
 const edit=async code=>{await card.click({button:'right'});await p.locator('#node-menu-status-trigger').click();await p.locator('#node-menu-status-'+code).click()};
 const exportMd=async()=>{await p.locator('.tree-export-trigger').click();await p.locator('[data-export-format=markdown]').click()};
 const proof=process.env.GOOSE_MOTION_PROOF;
 const shot=async(type,sel)=>{
   if(!proof)return;
   const anim=p.locator(sel);await anim.evaluate(e=>{const a=e.getAnimations()[0];if(!a)throw Error('active CSS animation expected');a.pause();a.currentTime=0;});
   for(let i=0;i<=10;i++){await anim.evaluate((e,i)=>e.getAnimations()[0].currentTime=i*16.667,i);await p.screenshot({path:path.join(proof,type+'-'+String(i).padStart(2,'0')+'.png'),timeout:5000});}
 };
 // Delay the *real* PUT: the action must not announce success before the server returns.
 let unblock,observed;const wait=new Promise(r=>unblock=r),seen=new Promise(r=>observed=r);
 await p.route('**/api/workspace',async r=>{if(r.request().method()==='PUT'){observed();await wait}await r.continue()});
 await edit('done');await seen;assert.equal(await mark.count(),0);unblock();await mark.waitFor();await p.unroute('**/api/workspace');
 assert.equal(await p.locator('.appbar-status').innerText(),'Status: Done');
 assert.equal(await p.evaluate(()=>getComputedStyle(document.querySelector('.status-done-receipt path')).animationName),'atlas-check-in');
 await shot('status','.status-done-receipt path');const response=await fetch(url+'/api/workspace');assert.equal((await response.json()).projects[0].trees[0].nodes[0].status,'done');
 // No-op/other status is not a completion; rejected PUT does not mutate data.
 await edit('doing');await p.waitForFunction(()=>document.querySelector('#canvas-node-review small')?.dataset.status==='doing');assert.equal(await mark.count(),0);
 await p.route('**/api/workspace',r=>r.request().method()==='PUT'?r.fulfill({status:409,json:{message:'fixture conflict'}}):r.continue());
 await edit('done');await p.getByRole('alert').filter({hasText:'fixture conflict'}).waitFor();assert.equal(await mark.count(),0);
 await p.unroute('**/api/workspace');await p.reload();await card.waitFor();
 const dl=p.waitForEvent('download');await exportMd();let file=await dl;assert.equal(await file.failure(),null);assert.match(fs.readFileSync(await file.path(),'utf8'),/Review export/);
 await arrow.waitFor();assert.equal(await p.locator('.appbar-status').innerText(),'Download started');await shot('export','.export-delivery-receipt .receipt-arrow');
 await p.route('**/api/export?**',r=>r.fulfill({status:503,json:{message:'fixture export error'}}));await exportMd();
 await p.getByRole('alert').filter({hasText:'fixture export error'}).waitFor();assert.equal(await arrow.count(),0);await p.unroute('**/api/export?**');
 for(const [mode,reduction,controls] of [['system','reduce',true],['on','reduce',true],['off','no-preference',true],['on','no-preference',false]]){
  await p.evaluate(({mode,controls})=>localStorage.setItem('goosedesk.motion.v1',JSON.stringify({mode,speed:'normal',controls,panels:true,lines:true})),{mode,controls});
  await p.emulateMedia({reducedMotion:reduction});await p.reload();await card.waitFor();let d=p.waitForEvent('download');await exportMd();await d;await arrow.waitFor();
  assert.equal(await arrow.evaluate(e=>getComputedStyle(e).animationName),'none');assert.equal(await arrow.evaluate(e=>getComputedStyle(e).transform),'none');
 }
 assert.deepEqual(err,[]);console.log('PASS: confirmed status only after real PUT, stale failure, independent browser download vs save, upstream export failure, four motion modes, actual Markdown content.');
}finally{if(b)await b.close();if(s&&s.exitCode===null){const e=once(s,'exit');s.kill();await e}; fs.rmSync(tmp,{recursive:true,force:true});}
})().catch(e=>{console.error(e);process.exitCode=1});

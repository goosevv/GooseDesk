// Real release WASM + local Rust API with a disposable DB. No provider or account needed.
const assert=require('node:assert/strict');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {mkdtempSync,rmSync}=require('node:fs');
const {tmpdir}=require('node:os');
const {join,resolve}=require('node:path');
const {chromium}=require(process.env.GOOSEDESK_TEST_PLAYWRIGHT || 'playwright');
const root=resolve(__dirname,'../../..');
const temp=mkdtempSync(join(tmpdir(),'goosedesk-pinned-scope-'));
const binary=process.env.GOOSEDESK_TEST_EXE || join(root,'target/debug',process.platform==='win32'?'goosedesk-server.exe':'goosedesk-server');
const server=spawn(binary,[],{cwd:root,stdio:['ignore','pipe','inherit'],env:{...process.env,GOOSEDESK_PORT:'0',
  GOOSEDESK_SEED_DEMO:'0',GOOSEDESK_DB_PATH:join(temp,'fixture.sqlite'),GOOSEDESK_WEB_DIR:process.env.GOOSEDESK_TEST_WEB || join(root,'crates/ui/dist')}});
const node=(id,title)=>({id,parent_id:null,title,kind:'task',status:'todo',notes:'',next_step:'',comments:[]});
const fixture={revision:0,projects:[{id:'p',title:'Fixture project',trees:[{id:'t',title:'Fixture tree',nodes:[node('a','Branch A'),node('b','Branch B')]}]}]};
const labels={
  ru:['Для ИИ','Вставить правки','Предпросмотр','Применить','Область экспорта и правок','Область предпросмотра','Ветка предпросмотра','Отмена','Точки восстановления','Область восстановления','Восстановить','Ветка'],
  uk:['Для ШІ','Вставити правки','Попередній перегляд','Застосувати','Обсяг експорту й правок','Обсяг попереднього перегляду','Гілка попереднього перегляду','Скасувати','Точки відновлення','Обсяг відновлення','Відновити','Гілка'],
  en:['For AI','Paste changes','Preview','Apply','Export and edit scope','Preview scope','Preview branch','Cancel','Restore points','Restore scope','Restore','Branch']
};
let browser;
(async()=>{
  let timer;
  let line;
  try {
    line=String((await Promise.race([once(server.stdout,'data'),new Promise((_,reject)=>{
      timer=setTimeout(()=>reject(Error('Local test server did not start')),6000);
      server.once('exit',code=>reject(Error('Local test server stopped: '+code)));
    })]))[0]);
  } finally {clearTimeout(timer);}
  const url=line.match(/http:\/\/127\.0\.0\.1:\d+/)?.[0];
  assert.ok(url,line);
  const ws=()=>fetch(url+'/api/workspace').then(r=>r.json());
  const seed=await fetch(url+'/api/workspace',{method:'PUT',headers:{'Content-Type':'application/json'},body:JSON.stringify(fixture)});
  assert.equal(seed.status,200,await seed.text());
  let launch={headless:true};
  if(process.env.GOOSEDESK_TEST_CHROMIUM) launch={...launch,executablePath:process.env.GOOSEDESK_TEST_CHROMIUM,args:['--no-sandbox','--disable-dev-shm-usage']};
  browser=await chromium.launch(launch);
  for(const [lang, names] of Object.entries(labels)){
    const [ai,paste,preview,apply,scopeName,lockedName,lockedBranch,cancel,checkpoints,restoreScope,restore,branchKind]=names;
    const page=await browser.newPage({viewport:{width:1440,height:930},reducedMotion:'reduce'});
    await page.addInitScript(l=>localStorage.setItem('goosedesk.lang',l),lang);
    page.setDefaultTimeout(6000);
    const errors=[];page.on('pageerror',e=>errors.push(String(e)));
    const actions=[];
    page.on('request',r=>{if(r.method()==='POST'&&r.url().includes('/api/patch/'))actions.push([new URL(r.url()).pathname,r.postDataJSON()]);});
    await page.goto(url);
    const button=(name,owner=page)=>owner.getByRole('button',{name,exact:true});
    const branchA=page.locator('#canvas-node-a');
    const branchB=page.locator('#canvas-node-b');
    const scope=page.getByRole('combobox',{name:scopeName,exact:true});
    const locked=page.getByRole('combobox',{name:lockedName,exact:true});
    const title=page.locator('#ai-scope-title');
    const banner=page.locator('.preview-banner');
    const label=page.locator('#checkpoint-restore-scope');
    const before=await ws();
    const patch={base_revision:before.revision,project_id:'p',tree_id:'t',
      operations:[{op:'update',id:'a',title:'New name '+lang}]};
    await branchA.click();
    await button(ai).click();
    await scope.selectOption('branch');
    assert.equal(await title.textContent(),'Branch A');
    await button(paste).click();
    await page.locator('textarea.patch-input').fill(JSON.stringify(patch));
    await button(preview).click();
    await banner.waitFor();
    assert.equal(await locked.isDisabled(),true);
    assert.equal(await locked.inputValue(),'branch');
    assert.equal(await locked.locator('option:checked').textContent(),lockedBranch);
    await branchA.getByText('New name '+lang,{exact:true}).waitFor();
    assert.equal(await title.textContent(),'Branch A','prospective rename must not replace pinned identification');
    await branchB.click();
    await page.locator('#canvas-node-b.selected').waitFor();
    assert.equal(await title.textContent(),'Branch A');
    assert.equal((await ws()).revision,before.revision);
    assert.equal(actions.at(-1)[1].scope_node_id,'a');
    await page.keyboard.press('Escape'); // Does not turn a preview into a write.
    assert.equal((await ws()).revision,before.revision);
    await button(cancel,banner).click();
    await banner.waitFor({state:'hidden'});
    assert.equal(await scope.isEnabled(),true);
    assert.equal(await title.textContent(),'Branch B','the inspected card becomes the prospective scope only after cancel');
    await branchA.getByText('Branch A',{exact:true}).waitFor();
    assert.equal((await ws()).revision,before.revision);

    // Repeating Preview while inspecting B must not silently retarget the draft.
    await branchA.click();
    await button(preview).click();
    await banner.waitFor();
    await branchB.click();
    const refetch=page.waitForResponse(r=>r.url().endsWith('/api/patch/preview'));
    await button(preview).click();
    assert.equal((await refetch).status(),200);
    assert.equal(actions.at(-1)[1].scope_node_id,'a');
    assert.equal(await title.textContent(),'Branch A');
    await button(apply).click();
    await banner.waitFor({state:'hidden'});
    let saved=await ws();
    assert.equal(actions.at(-1)[0],'/api/patch/apply');
    assert.equal(actions.at(-1)[1].scope_node_id,'a');
    assert.equal(saved.revision,before.revision+1);
    assert.deepEqual(saved.projects[0].trees[0].nodes.map(n=>n.title),['New name '+lang,'Branch B']);

    // Checkpoint scope is bound to the chosen snapshot even while inspecting another card.
    await button(checkpoints).click();
    const entry=page.locator('.checkpoint').first();
    await button(preview,entry).click();
    await banner.waitFor();
    await branchB.click();
    assert.ok((await label.textContent()).includes(restoreScope+': '+branchKind+' · Branch A'));
    assert.equal(await button(restore).getAttribute('aria-describedby'),'checkpoint-restore-scope');
    await button(restore).click();
    await banner.waitFor({state:'hidden'});
    saved=await ws();
    assert.deepEqual(saved.projects[0].trees[0].nodes.map(n=>n.title),['Branch A','Branch B']);
    assert.equal(saved.revision,before.revision+2);

    // Whole-tree previews stay whole when focus moves onto any card.
    await button(paste).click();
    await scope.selectOption('whole');
    await page.locator('textarea.patch-input').fill(JSON.stringify({...patch,base_revision:saved.revision}));
    await button(preview).click();
    await banner.waitFor();
    await branchB.click();
    assert.equal(await locked.inputValue(),'whole');
    assert.equal(await title.textContent(),'Fixture tree','whole scope names the saved tree, not the selected card');
    assert.equal(actions.at(-1)[1].scope_node_id,undefined);
    await button(cancel,banner).click();
    await banner.waitFor({state:'hidden'});
    assert.equal((await ws()).revision,saved.revision);
    assert.deepEqual(errors,[]);
    await page.close();
  }
  console.log('PASS: RU/UK/EN; A stays pinned while inspecting B; repeated preview and apply agree; rename uses saved title; cancel does not write; checkpoint restores A only; whole-tree scope stays whole.');
})().catch(e=>{console.error(e);process.exitCode=1;}).finally(async()=>{
  if(browser) await browser.close();
  if(server.exitCode===null && server.signalCode===null){const exited=once(server,'exit');server.kill();await exited;}
  rmSync(temp,{recursive:true,force:true});
});

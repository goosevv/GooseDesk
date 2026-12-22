// Real Rust server + built Leptos UI. No access to the personal DB, AI or updater.
const assert = require('node:assert/strict');
const {spawn} = require('node:child_process');
const {mkdtempSync, mkdirSync, rmSync} = require('node:fs');
const {tmpdir} = require('node:os');
const {resolve, join} = require('node:path');
const {chromium} = require(process.env.GOOSEDESK_TEST_PLAYWRIGHT || 'playwright');
const root = resolve(__dirname, '../../..'), temp = mkdtempSync(join(tmpdir(), 'atlas-orange-'));
const web = process.env.GOOSEDESK_TEST_WEB || join(root, 'crates/ui/dist');
const exe = process.env.GOOSEDESK_TEST_EXE || join(root, 'target/debug', process.platform === 'win32' ? 'goosedesk-server.exe' : 'goosedesk-server');
const server = spawn(exe, [], {cwd:root, env:{...process.env, GOOSEDESK_DB_PATH:join(temp,'sample.sqlite'), GOOSEDESK_WEB_DIR:web, GOOSEDESK_PORT:'0', GOOSEDESK_SEED_DEMO:'0'}, stdio:['ignore','pipe','inherit']});
const card=(id,parent_id,title,status,notes='')=>({id,parent_id,title,kind:'task',status,notes,next_step:'',comments:[]});
const fixture={revision:0,projects:[{id:'project',title:'Запуск сайта',trees:[{id:'plan',title:'План запуска',nodes:[
  card('root',null,'Запуск сайта','todo'),card('landing','root','Посадочная страница','doing','Проверить форму на мобильном.'),
  card('copy','root','Тексты и редактура','done'),card('art','root','Выбрать иллюстрации','todo'),
  card('ios','landing','Проверить на iOS','frozen'),card('form','landing','Проверить форму','todo')
]}]}]};
const save = process.env.GOOSEDESK_TEST_SCREENSHOTS;
let browser;
(async()=>{
  const url=await new Promise((res,rej)=>{const timer=setTimeout(()=>rej(Error('server startup timeout')),12000); server.once('error',e=>{clearTimeout(timer);rej(e)});server.stdout.on('data',b=>{const m=/http:\/\/127\.0\.0\.1:\d+/.exec(b.toString());if(m){clearTimeout(timer);res(m[0])}})});
  const put=await fetch(url+'/api/workspace',{method:'PUT',headers:{'content-type':'application/json'},body:JSON.stringify(fixture)});assert.equal(put.status,200);
  const ws=()=>fetch(url+'/api/workspace').then(r=>r.json());
  browser=await chromium.launch({headless:true,...(process.env.GOOSEDESK_TEST_CHROMIUM?{executablePath:process.env.GOOSEDESK_TEST_CHROMIUM,args:['--no-sandbox','--disable-dev-shm-usage']}: {})});
  const page=await browser.newPage({viewport:{width:1440,height:880},reducedMotion:'reduce'});page.setDefaultTimeout(6000);
  const btn=(s)=>page.getByRole('button',{name:s,exact:true});
  const shot=async name=>{if(save){mkdirSync(save,{recursive:true});await page.screenshot({path:join(save,name+'.png'),animations:'disabled'});}};
  const errors=[]; page.on('pageerror',e=>errors.push(String(e)));await page.goto(url);
  await page.locator('#canvas-node-landing').click();await page.evaluate(()=>document.fonts.ready);
  for(const theme of ['light','dark']){
    const fg=theme==='dark'?'rgb(242, 140, 40)':'rgb(181, 74, 13)';
    assert.equal(await page.locator('.desk').getAttribute('data-theme'),theme);
    assert.equal(await page.locator('#canvas-node-landing').evaluate(e=>getComputedStyle(e).borderTopColor),fg);
    for(const [id,state] of [['landing','doing'],['copy','done'],['art','todo'],['ios','frozen']]){
      const style=await page.locator('#canvas-node-'+id+' small').evaluate(e=>{const s=getComputedStyle(e,'::before');return [s.borderTopStyle,s.borderTopColor]});
      const edge=await page.locator('.connection[data-edge-status="'+state+'"]').first().evaluate(e=>getComputedStyle(e).stroke);
      assert.deepEqual(style,[['doing','todo'].includes(state)?'dashed':'solid',edge]);
    }
    await shot('map-'+theme);
    if(theme==='light')await btn('Переключить тему').click();
  }
  await btn('Для ИИ').click();await btn('Вставить правки').click();
  const input=page.locator('.patch-input'),details=page.locator('.patch-source'), apply=btn('Применить'),preview=btn('Предпросмотр');
  const oldNote='Проверить форму на мобильном.',newNote='Проверить форму на мобильном и на компьютере.';
  const initial=await ws();
  const draft={project_id:'project',tree_id:'plan',base_revision:initial.revision,operations:[{op:'update',id:'landing',notes:newNote}]};
  await input.fill(JSON.stringify(draft,null,2));await preview.click();await page.locator('.preview-cards').waitFor();
  assert.equal(await page.locator('#ai-scope-title').textContent(),'План запуска');
  assert.equal(await details.evaluate(e=>e.open),false);
  assert.equal(await page.locator('.preview-field dd').nth(0).textContent(),oldNote);
  assert.equal(await page.locator('.preview-field dd').nth(1).textContent(),newNote);
  assert.equal(await apply.evaluate(e=>Boolean(document.querySelector('.preview-field dd:last-child').compareDocumentPosition(e)&Node.DOCUMENT_POSITION_FOLLOWING)),true);
  assert.equal((await ws()).revision,initial.revision);
  for(const theme of ['dark','light']){
    assert.equal(await page.locator('.desk').getAttribute('data-theme'),theme);await shot('review-'+theme);
    if(theme==='dark')await btn('Переключить тему').click();
  }
  for (const width of [1280,1024]) {
    await page.setViewportSize({width,height:720});
    assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth+1),'no horizontal viewport overflow at '+width);
    await apply.scrollIntoViewIfNeeded();assert.ok(await apply.isVisible());
  }
  await page.setViewportSize({width:1440,height:880});
  await details.locator('summary').click();await input.fill('{}');assert.equal(await apply.isDisabled(),true);
  assert.equal(await input.evaluate(e=>e===document.activeElement),true);assert.equal(await details.evaluate(e=>e.open),true);
  await input.fill(JSON.stringify(draft));await preview.click();await page.locator('.preview-cards').waitFor();
  await page.locator('.preview-banner').getByRole('button',{name:'Отмена'}).click();assert.equal((await ws()).revision,initial.revision);
  await preview.click();await page.locator('.preview-cards').waitFor();
  const post=page.waitForResponse(r=>r.url().endsWith('/api/patch/apply')&&r.ok());await apply.click();await post;
  assert.equal((await ws()).projects[0].trees[0].nodes.find(x=>x.id==='landing').notes,newNote);
  await page.locator('.preview-banner').waitFor({state:'hidden'});
  const undo=btn('Отменить действие');await undo.click();
  await page.waitForFunction(async text=>(await fetch('/api/workspace').then(r=>r.json())).projects[0].trees[0].nodes.find(x=>x.id==='landing').notes===text,oldNote);
  assert.deepEqual(errors,[]);console.log('PASS: two themes, four status swatches, fixed scope, diff-before-apply, source disclosure, invalidation/focus, cancel, apply and undo');
})().catch(e=>{console.error(e);process.exitCode=1}).finally(async()=>{await browser?.close();server.kill();await new Promise(r=>server.exitCode!==null||server.signalCode!==null?r():server.once('exit',r));rmSync(temp,{recursive:true,force:true})});

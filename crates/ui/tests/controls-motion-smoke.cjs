// Real local Rust service and built Leptos/WASM, no network or personal workspace.
const assert = require('node:assert/strict');
const {spawn} = require('node:child_process');
const {mkdtempSync,rmSync,mkdirSync} = require('node:fs');
const {tmpdir} = require('node:os');
const {join,resolve} = require('node:path');
const {chromium} = require(process.env.GOOSEDESK_TEST_PLAYWRIGHT || 'playwright');
const root=resolve(__dirname,'../../..'), dir=mkdtempSync(join(tmpdir(),'gd-motion-'));
const server=spawn(process.env.GOOSEDESK_TEST_EXE || join(root,'target/debug',process.platform==='win32'?'goosedesk-server.exe':'goosedesk-server'),[],{cwd:root,env:{...process.env,GOOSEDESK_PORT:'0',GOOSEDESK_DB_PATH:join(dir,'smoke.sqlite'),GOOSEDESK_WEB_DIR:process.env.GOOSEDESK_TEST_WEB||join(root,'crates/ui/dist'),GOOSEDESK_SEED_DEMO:'0'},stdio:['ignore','pipe','inherit']});
let browser;
const style=(el,prop)=>el.evaluate((e,k)=>getComputedStyle(e)[k],prop);
const wait=(page,ms=210)=>page.waitForTimeout(ms);
const channels=['controls','panels','lines'];
const names={ru:['Анимации','Показать пример'],uk:['Анімації','Показати приклад'],en:['Animations','Play sample']};
const contrast=(a,b)=>{
 const lum=c=>c.match(/[\d.]+/g).slice(0,3).map(v=>v/255).map(v=>v<=0.04045?v/12.92:((v+.055)/1.055)**2.4).reduce((s,v,i)=>s+v*[.2126,.7152,.0722][i],0);
 const x=lum(a),y=lum(b); return (Math.max(x,y)+.05)/(Math.min(x,y)+.05);
};
(async()=>{
 const url=await new Promise((ok,bad)=>{const t=setTimeout(()=>bad(Error('Server startup timed out')),6000);server.on('error',e=>{clearTimeout(t);bad(e)});server.stdout.on('data',s=>{const m=String(s).match(/http:\/\/127\.0\.0\.1:\d+/);if(m){clearTimeout(t);ok(m[0])}})});
 const nodes=['done','doing','todo','frozen'].map((status,i)=>({id:'n'+i,title:['Control map','Build task','Prepare task','Parked task'][i],kind:'task',status,parent_id:i?'n0':null,notes:'',next_step:'',comments:[]}));
 const put=await fetch(url+'/api/workspace',{method:'PUT',headers:{'Content-Type':'application/json'},body:JSON.stringify({revision:0,projects:[{id:'p',title:'Atlas',trees:[{id:'t',title:'Routes',nodes,links:[]}]}]})});
 assert.ok(put.ok,await put.text());
 const dbBefore=await (await fetch(url+'/api/workspace')).text();
 browser=await chromium.launch(process.env.GOOSEDESK_TEST_CHROMIUM?{executablePath:process.env.GOOSEDESK_TEST_CHROMIUM,args:['--no-sandbox','--disable-dev-shm-usage']}:undefined);
 for(const [lang,theme,width] of [['ru','light',1280],['uk','dark',390],['en','dark',1280]]) {
  const [heading,preview]=names[lang];
  const page=await browser.newPage({viewport:{width,height:800},reducedMotion:'no-preference'});
  const errors=[];page.on('pageerror',e=>errors.push(e.message));page.setDefaultTimeout(6500);
  await page.addInitScript(([l,t])=>{localStorage.setItem('goosedesk.lang',l);localStorage.setItem('goosedesk.theme',t)},[lang,theme]);
  await page.goto(url);const desk=page.locator('.desk'), btn=page.locator('.actions>.primary'), secondary=page.locator('.actions>.secondary');
  const trigger=page.getByRole('button',{name:{ru:'Настройки анимаций',uk:'Налаштування анімацій',en:'Animation settings'}[lang],exact:true}),modal=page.getByRole('dialog',{name:heading,exact:true});
  const edge=page.locator('.connection[data-edge-status=doing]').first(),planned=page.locator('.connection[data-edge-status=todo]').first(),frozen=page.locator('.connection[data-edge-status=frozen]').first();
  const mode=v=>modal.locator('.motion-mode label').filter({has:page.locator('input[value="'+v+'"]')}).click();
  const speed=v=>modal.locator('.motion-speed label').filter({has:page.locator('input[value="'+v+'"]')}).click();
  const durations=async(target)=>+(await style(target,'transitionDuration')).split(',')[0].replace('s','');
  await edge.waitFor(); assert.equal(await desk.getAttribute('data-motion'),'system');
  assert.equal(await style(edge,'animationName'),'goosedesk-moving-edge'); assert.equal(await style(planned,'animationName'),'goosedesk-moving-edge');
  assert.equal(await style(frozen,'animationName'),'none'); const dash=await style(edge,'strokeDasharray'),stroke=await style(edge,'stroke');
  for(const [control,kind] of [[btn,'primary'],[secondary,'secondary']]){
   await page.mouse.move(0,0);await wait(page);const neutral=await style(control,'backgroundColor');const box=await control.boundingBox();
   assert.ok(contrast(neutral,await style(control,'color'))>=4.5,kind+' text contrast');
   await control.hover();await wait(page);const hover=await style(control,'backgroundColor');assert.notEqual(hover,neutral);
   await page.mouse.down();await wait(page);const press=await style(control,'backgroundColor');assert.notEqual(press,hover);
   assert.ok(contrast(press,await style(control,'color'))>=4.5,kind+' press contrast');
   assert.deepEqual(await control.boundingBox(),box,'press cannot move hit area: '+kind);
   await page.mouse.move(0,0);await page.mouse.up();
  }
  // Same key path used by keyboard users: focus ring and trap, Esc restores trigger.
  await trigger.focus();await page.keyboard.press('Tab');await page.keyboard.press('Shift+Tab');assert.equal(await trigger.evaluate(e=>e.matches(':focus-visible')),true);
  await page.keyboard.press('Enter');await modal.waitFor();await wait(page);
  assert.equal(await modal.locator('.motion-mode input:checked').evaluate(e=>document.activeElement===e),true);
  const box=await modal.boundingBox(); assert.ok(box.x>=0&&box.x+box.width<=width+1,'no narrow overflow');
  assert.equal(await modal.evaluate(e=>e.clientWidth>=e.scrollWidth-1),true);
  const ss=process.env.GOOSEDESK_TEST_SCREENSHOTS;
  if(ss){mkdirSync(ss,{recursive:true});await page.screenshot({path:join(ss,'motion-'+lang+'.png')});}
  await page.keyboard.press('Escape');await modal.waitFor({state:'hidden'});await wait(page,60);
  assert.equal(await trigger.evaluate(e=>document.activeElement===e),true);
  await page.emulateMedia({reducedMotion:'reduce'});assert.equal(await style(edge,'animationName'),'none');
  assert.equal(await durations(btn),0);assert.equal(await style(edge,'strokeDasharray'),dash);assert.equal(await style(edge,'stroke'),stroke);
  await trigger.click();await mode('on');assert.equal(await style(edge,'animationName'),'goosedesk-moving-edge','explicit on overrides reduced system');
  for(const [value,expected] of [['fast',.100],['normal',.140],['slow',.185]]){await speed(value);assert.equal(await durations(btn),expected);}
  assert.equal(await style(edge,'animationDuration'),'2.5s');
  await modal.getByRole('button',{name:preview}).click();
  assert.equal(await modal.locator('[data-played=yes] .sample-line').count(),1);
  assert.equal(await style(modal.locator('.sample-line'),'animationIterationCount'),'1');
  await modal.locator('[name=lines]').uncheck();assert.equal(await style(edge,'animationName'),'none');assert.equal(await style(edge,'strokeDasharray'),dash);assert.equal(await durations(btn),.185);
  await modal.locator('[name=controls]').uncheck();assert.equal(await durations(btn),0);assert.equal(await style(modal.locator('.sample-control'),'animationName'),'none');
  await modal.locator('[name=panels]').uncheck();assert.equal(await style(modal,'animationName'),'none');
  for(const c of channels)await modal.locator('[name='+c+']').check();
  await mode('off');assert.equal(await style(edge,'animationName'),'none');assert.equal(await durations(btn),0);assert.equal(await style(modal,'animationName'),'none');
  assert.equal(await modal.locator('[name=lines]').isDisabled(),true);
  // No system setting changes leak into an explicit mode.
  await page.emulateMedia({reducedMotion:'no-preference'});assert.equal(await style(edge,'animationName'),'none');
  await page.reload();await edge.waitFor();assert.equal(await desk.getAttribute('data-motion'),'off');assert.equal(await desk.getAttribute('data-motion-speed'),'slow');assert.equal(await style(edge,'animationName'),'none');
  await trigger.click();await modal.locator('.modal-actions .secondary').click();assert.equal(await desk.getAttribute('data-motion'),'system');assert.equal(await durations(btn),.14);
  assert.equal(await style(edge,'animationDuration'),'1.8s');for(const c of channels)assert.ok(await modal.locator('[name='+c+']').isChecked());
  await modal.locator('.modal-actions .primary').click();
  await btn.click();assert.equal(await style(page.locator('.modal-backdrop>.modal'),'animationName'),'atlas-surface-in');await page.locator('.modal-actions .secondary').click();
  // Cancel restores focus on the next animation frame. Wait before moving focus
  // to the card so the scheduled restoration cannot steal the keyboard shortcut.
  await page.locator('.modal-backdrop>.modal').waitFor({state:'hidden'});
  await page.waitForFunction(()=>document.activeElement?.matches('.actions>.primary'),null,{timeout:6500});
  const card=page.locator('#canvas-node-n1');
  await card.focus();
  assert.equal(await card.evaluate(e=>document.activeElement===e),true);
  await page.keyboard.press('Shift+F10');
  assert.equal(await style(page.locator('.canvas-menu'),'animationName'),'atlas-surface-in');
  await page.keyboard.press('Escape');
  assert.deepEqual(errors,[]);await page.close();console.log(lang,theme,width,'states, contrast, focus, system/overrides, categories, speed, sample, persistence and reset: OK');
 }
 assert.equal(await (await fetch(url+'/api/workspace')).text(),dbBefore,'preferences must not mutate workspace data');
})().catch(err=>{console.error(err);process.exitCode=1}).finally(async()=>{if(browser)await browser.close();server.kill();server.on('close',()=>rmSync(dir,{recursive:true,force:true}));});

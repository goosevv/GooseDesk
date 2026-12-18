// Real optimized GooseDesk WASM, with mocked local HTTP API and Tauri bridge.
// No server, Windows session, account, Codex or Claude binary is contacted.
const assert = require('node:assert/strict');
const { existsSync, readFileSync } = require('node:fs');
const { extname, resolve } = require('node:path');
const { chromium } = require(process.env.GOOSEDESK_TEST_PLAYWRIGHT || 'playwright');
const dist = resolve(process.env.GOOSEDESK_TEST_WEB || process.argv[2] || 'crates/ui/dist');
const app = 'http://127.0.0.1:4319';
const other = 'http://127.0.0.1:4320';
const linux = 'http://127.0.0.1:4321';
const unsupported = 'http://127.0.0.1:4931';
const fixture = {revision:3,projects:[{id:'project-QA',title:'Mock Project',trees:[
  {id:'tree-QA',title:'Mock Tree',nodes:[
    {id:'node-QA',parent_id:null,title:'Mock Card',kind:'task',status:'todo',notes:'NOT_IPC_DATA'},
    {id:'node-nested-QA',parent_id:'node-QA',title:'Nested Mock Card',kind:'task',status:'doing'}
  ]}
]}]};
const expected = {
  ru:['Открыть в Codex Desktop','Открыть в Claude Code'],
  uk:['Відкрити в Codex Desktop','Відкрити в Claude Code'],
  en:['Open in Codex Desktop','Open in Claude Code']
};
const types={'.html':'text/html; charset=utf-8','.css':'text/css','.js':'application/javascript','.wasm':'application/wasm','.svg':'image/svg+xml','.woff2':'font/woff2'};
(async()=>{
  let launch={headless:true};
  if(process.env.GOOSEDESK_TEST_CHROMIUM_HELPER){
    const helper=(await import(process.env.GOOSEDESK_TEST_CHROMIUM_HELPER)).default;
    launch={...launch,executablePath:await helper.executablePath(),args:helper.args};
  } else if(process.env.GOOSEDESK_TEST_CHROMIUM){
    launch={...launch,executablePath:process.env.GOOSEDESK_TEST_CHROMIUM,args:['--no-sandbox','--disable-dev-shm-usage']};
  }
  const browser = await chromium.launch(launch);
  async function load(origin, bridge, lang, theme='light', fail=false, unix=false) {
    const page=await browser.newPage({viewport:{width:1250,height:850},reducedMotion:'reduce'});
    const errors=[];
    page.on('pageerror',e=>errors.push(e.message));
    page.setDefaultTimeout(5000);
    await page.addInitScript(({bridge,lang,theme,fail,unix})=>{
      localStorage.setItem('goosedesk.lang',lang);
      localStorage.setItem('goosedesk.theme',theme);
      window.recordedCalls=[];
      if(unix) Object.defineProperty(window,'__GOOSEDESK_UNIX_PROVIDER_REVIEW',{value:true});
      if(bridge) window.__TAURI_INTERNALS__={invoke:async(command,params)=>{window.recordedCalls.push([command,params]); if (fail) throw Error('mock review failure');}};
    },{bridge,lang,theme,fail,unix});
    await page.route('**/*',r=>{
      const uri=new URL(r.request().url());
      if(uri.origin!==origin) return r.abort();
      if(uri.pathname==='/api/workspace') return r.fulfill({json:fixture});
      if(uri.pathname==='/api/update/status') return r.fulfill({json:{current_version:'0.6.5'}});
      if(uri.pathname==='/api/checkpoints') return r.fulfill({json:{checkpoints:[]}});
      const filename=resolve(dist,'.'+(uri.pathname==='/'?'/index.html':uri.pathname));
      if(!filename.startsWith(dist+'/')||!existsSync(filename)) return r.fulfill({status:404});
      return r.fulfill({body:readFileSync(filename),contentType:types[extname(filename)]});
    });
    await page.goto(origin+'/');
    const card=page.locator('#canvas-node-node-nested-QA');
    await card.waitFor();
    return {page,card,errors};
  }
  try {
    // A deferred initial focus must not undo early keyboard navigation.
    {
      const {page}=await load(app,true,'en','dark');
      try {
        const result=await page.evaluate(async()=>{
          const raf=window.requestAnimationFrame.bind(window), held=[];
          window.requestAnimationFrame=fn=>(held.push(fn),held.length);
          let before;
          try{
            const card=document.querySelector('#canvas-node-node-nested-QA');
            card.focus();
            card.dispatchEvent(new KeyboardEvent('keydown',{key:'F10',shiftKey:true,bubbles:true}));
            await new Promise(r=>setTimeout(r,0));
            const item=document.querySelector('#node-menu-codex');
            if(!item)throw Error('Open menu did not render the Codex action');
            item.focus();
            item.dispatchEvent(new KeyboardEvent('keydown',{key:'ArrowDown',bubbles:true}));
            before=document.activeElement.id;
          } finally {window.requestAnimationFrame=raf;for(const fn of held)raf(fn);}
          await new Promise(done=>raf(()=>raf(done)));
          return {before,after:document.activeElement.id,frames:held.length};
        });
        assert.ok(result.frames>0,'the test must exercise deferred focus');
        assert.equal(result.before,'node-menu-claude');
        assert.equal(result.after,result.before,'initial RAF must not steal keyboard navigation');
      } finally {await page.close();}
    }
    for(const [origin,bridge,unix] of [[app,false,false],[other,true,false],[linux,true,false],[linux,false,true],[unsupported,true,true]]) {
      const {page,card,errors}=await load(origin,bridge,'en','light',false,unix);
      await card.click({button:'right'});
      await page.getByRole('menu').waitFor();
      assert.equal(await page.locator('#node-menu-codex,#node-menu-claude').count(),0);
      assert.equal(await page.locator('#goosedesk-codex-settings').count(),0);
      assert.deepEqual(await page.evaluate(()=>window.recordedCalls),[]);
      assert.deepEqual(errors,[]);
      await page.close();
    }
    for(const lang of Object.keys(expected)) for(const theme of ['light','dark']) {
      const {page,card,errors}=await load(app,true,lang,theme);
      const [codex,claude]=expected[lang];
      const open=async()=>{await card.press('Shift+F10'); await page.getByRole('menu').waitFor();};
      await open();
      const items=[page.getByRole('menuitem',{name:codex,exact:true}),page.getByRole('menuitem',{name:claude,exact:true})];
      const shapes=[];
      for(const item of items) {
        const icon=item.locator('img');
        assert.equal(await item.getAttribute('aria-haspopup'),'dialog');
        assert.equal(await icon.getAttribute('alt'),'');
        assert.equal(await item.locator('.handoff-logo').getAttribute('aria-hidden'),'true');
        await icon.evaluate(e=>e.decode());
        assert.ok((await icon.boundingBox()).height>=18);
        shapes.push(await icon.getAttribute('src'));
      }
      assert.deepEqual(shapes,[
        '/provider-marks/openai-blossom-'+(theme==='dark'?'white':'black')+'.svg',
        '/provider-marks/claude-logo.svg'
      ]);
      assert.deepEqual(await page.evaluate(()=>window.recordedCalls),[]);
      for(let i=0;i<items.length;i++){
        if(i===1){
          await open();
          await items[0].focus();
          await page.keyboard.press('ArrowDown');
          assert.equal(await page.evaluate(()=>document.activeElement.id),'node-menu-claude');
          await page.keyboard.press('Enter');
        } else await items[0].click();
        await page.getByRole('menu').waitFor({state:'hidden'});
        assert.deepEqual(await page.evaluate(()=>window.recordedCalls.at(-1)),[
          i===0?'codex_open_review':'claude_open_review',
          {scope:{project:'project-QA',tree:'tree-QA',node:'node-nested-QA',lang,dark:theme==='dark'}}
        ]);
      }
      assert.equal(await page.evaluate(()=>window.recordedCalls.length),2);
      assert.deepEqual(errors,[]);
      await page.close();
    }
    for(const origin of [other,linux]) {
      const {page,card,errors}=await load(origin,true,'en','dark',false,true);
      try {
        assert.equal(await page.locator('#goosedesk-codex-settings').count(),0,
          'POSIX map must not inherit Windows settings');
        for(const [seller,command] of [['codex','codex_open_review'],['claude','claude_open_review']]){
          await card.press('Shift+F10');
          await page.locator('#node-menu-'+seller).click();
          assert.deepEqual(await page.evaluate(()=>window.recordedCalls.at(-1)),[command,{
            scope:{project:'project-QA',tree:'tree-QA',node:'node-nested-QA',lang:'en',dark:true}
          }]);
        }
        assert.equal(await page.evaluate(()=>window.recordedCalls.length),2);
        assert.deepEqual(errors,[]);
      } finally {await page.close();}
    }
    const {page,card}=await load(app,true,'ru','dark',true);
    await page.setViewportSize({width:750,height:390});
    await card.dispatchEvent('contextmenu',{button:2,clientX:745,clientY:388});
    const rect=await page.getByRole('menu').boundingBox();
    assert.ok(rect.y>=0 && rect.y+rect.height <= 390,JSON.stringify(rect));
    assert.ok(rect.x>=0 && rect.x+rect.width <= 750,JSON.stringify(rect));
    await page.getByRole('menuitem',{name:expected.ru[1],exact:true}).click();
    await page.getByText(/Не удалось открыть окно Claude Code/).waitFor();
    await page.close();
    console.log('PASS: 3 languages × 2 themes; unchanged local provider marks, keyboard and pointer, scoped provider dispatch, browser/origin/bootstrap guard, both native POSIX map routes, Windows-only settings kept separate, short viewport, and localized failure.');
  } finally { await browser.close(); }
})().catch(e=>{console.error(e);process.exitCode=1});

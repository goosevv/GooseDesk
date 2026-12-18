// Exercise both actual bundled WebView documents under the app's CSP, without
// a real Codex install or access to any project. Test native dispatch separately on Windows.
const {chromium}=require('playwright');
const assert=require('node:assert/strict'),fs=require('node:fs'),path=require('node:path');
(async()=>{
  const browser=await chromium.launch({headless:true,...(process.env.GOOSEDESK_TEST_CHROMIUM?{executablePath:process.env.GOOSEDESK_TEST_CHROMIUM}:{}),args:['--no-sandbox']});
  const root=path.join(__dirname,'../codex-review');
  const csp=JSON.parse(fs.readFileSync(path.join(__dirname,'../tauri.conf.json'))).app.security.csp;
  try{
    for(const doc of ['codex-settings','codex']){
      for(const [lang,dark] of [['ru',true],['uk',false],['en',true]]){
        const page=await browser.newPage({viewport:{width:520,height:480}});
        await page.route('http://tauri.localhost/**',async route=>{
          const file=new URL(route.request().url()).pathname.slice(1);
          if(![doc+'.html',doc+'.css',doc+'.js','popup-caption.js','popup-caption.css'].includes(file))return route.abort();
          await route.fulfill({contentType:file.endsWith('.js')?'text/javascript':file.endsWith('.css')?'text/css':'text/html',headers:{'Content-Security-Policy':csp},body:fs.readFileSync(path.join(root,file))});
        });
        await page.addInitScript(({lang,dark})=>{
          window.actions=[];window.wide=false;
          window.__TAURI_INTERNALS__={invoke:async(cmd,payload)=>{
            if(cmd==='codex_review')return {lang,dark,card:{title:'test',project:'p',tree:'t',prompt:'draft',revision:1},folder:null,models:[],previous:[]};
            if(cmd==='codex_settings')return {lang,dark,cli:null,cli_version:'test',connection:{status:'unchecked',models:[]}};
            if(cmd==='codex_popup_caption'){
              if(Object.keys(payload).join()!=='action') throw new Error('Cross-window payload');
              const {action}=payload;window.actions.push(action);
              if(action==='toggle_maximize')window.wide=!window.wide;
              return window.wide;
            }
            throw new Error('Unexpected command');
          }};
        },{lang,dark});
        await page.goto('http://tauri.localhost/'+doc+'.html');
        const bar=page.locator('#popup-caption');
        await bar.waitFor();assert.equal(await bar.locator('button').count(),3);
        await page.waitForFunction(()=>window.actions.includes('status'));
        assert.equal(await bar.evaluate(e=>getComputedStyle(e).backgroundColor),await page.locator('body').evaluate(e=>getComputedStyle(e).backgroundColor));
        const labels={ru:['Развернуть','Восстановить','Закрыть'],uk:['Розгорнути','Відновити','Закрити'],en:['Maximize','Restore','Close']}[lang];
        await page.getByRole('button',{name:labels[0],exact:true}).click();
        await page.getByRole('button',{name:labels[1],exact:true}).click();
        assert.equal((await page.evaluate(()=>window.actions)).includes('start_dragging'),false);
        const bounds=await page.locator('.popup-caption-drag').boundingBox();
        await page.mouse.move(bounds.x+24,bounds.y+18); await page.mouse.down();
        await page.mouse.move(bounds.x+36,bounds.y+18); await page.mouse.up();
        await page.locator('.popup-caption-drag').dblclick();
        await page.getByRole('button',{name:labels[1],exact:true}).waitFor();
        await page.evaluate(()=>{window.wide=false;dispatchEvent(new Event('resize'))});
        await page.getByRole('button',{name:labels[0],exact:true}).waitFor();
        await bar.locator('[data-caption=min]').click();
        await page.evaluate(()=>window.scrollBy(0,500));assert.equal(Math.round((await bar.boundingBox()).y),0);
        const x=page.getByRole('button',{name:labels[2],exact:true});
        await x.focus();await page.keyboard.press('Enter');
        const actions=(await page.evaluate(()=>window.actions)).filter(a=>a!=='status');
        assert.deepEqual(actions,['toggle_maximize','toggle_maximize','start_dragging','toggle_maximize','minimize','close']);
        if(process.env.GOOSEDESK_POPUP_SCREENSHOTS && lang==='ru'){
          await page.evaluate(()=>{document.activeElement.blur();scrollTo(0,0)});
          await page.mouse.move(4,110);
          await page.screenshot({path:path.join(process.env.GOOSEDESK_POPUP_SCREENSHOTS,doc+'-popup.png')});
        }
        await page.close();
      }
    }
    console.log('PASS: both shipped popup documents, RU/UK/EN, theme match, sticky caption, isolated drag, double-click, minimize/restore, keyboard close and resize state');
  }finally{await browser.close();}
})().catch(e=>{console.error(e);process.exitCode=1});

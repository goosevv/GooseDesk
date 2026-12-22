// User entry points against the optimized WASM bundle. The native bridge is a
// test double; no desktop globals are trusted and no disk save is performed.
const assert=require('node:assert/strict');
const {readFileSync}=require('node:fs');
const {resolve,extname}=require('node:path');
const {chromium}=require(process.env.GOOSEDESK_TEST_PLAYWRIGHT||'playwright');
const dist=resolve(process.env.GOOSEDESK_TEST_WEB||'crates/ui/dist');
const fakeWorkspace={revision:7,projects:[{id:'p',title:'Fixture',trees:[{id:'t',title:'Ветка для теста',nodes:[
  {id:'sample',title:'Original task',parent_id:null,kind:'task',status:'todo',notes:'Local note',next_step:'',comments:[{id:'secretcomment',text:'Only in transfer'}]},
]}]}]};
const transfer={format:'goosedesk-workspace',version:2,projects:fakeWorkspace.projects,positions:[]};
const type={'.html':'text/html','.js':'application/javascript','.wasm':'application/wasm','.css':'text/css','.svg':'image/svg+xml','.woff2':'font/woff2'};
(async()=>{
  const browser=await chromium.launch({headless:true, ...(process.env.GOOSEDESK_TEST_CHROMIUM?{
    executablePath:process.env.GOOSEDESK_TEST_CHROMIUM,args:['--no-sandbox','--disable-dev-shm-usage']}: {})});
  try{
    for(const port of [4319,4320,4321]){
      const transport=port===4319?"custom-fetch":"post-message";
      const page=await browser.newPage({viewport:{width:1000,height:735},acceptDownloads:true});
      const origin='http://127.0.0.1:'+port;
      const errors=[];const downloads=[];page.on('pageerror',error=>errors.push(error.message));
      page.on('download',download=>downloads.push(download.suggestedFilename()));
      await page.addInitScript(transport=>{
        localStorage.setItem('goosedesk.lang','en');
        Object.defineProperty(window,'__GOOSEDESK_NATIVE_EXPORT_SAVE_AS',{value:true});
        window.saves=[];window.outcome='saved';
        window.__TAURI_INTERNALS__={invoke:async(command,payload,options)=>{
          if(command!=='save_export_file')throw Error('Unexpected command: '+command);
          if(options!==undefined || Object.getPrototypeOf(payload)!==Object.prototype){
            throw Error('Export requires a plain, self-contained JSON payload');
          }
          // Take the same serialization paths as pinned Tauri without opening
          // native choosers. postMessage wraps the JSON object in another object.
          const wire=JSON.stringify(transport==='post-message'?{cmd:command,payload}:payload);
          const parsed=JSON.parse(wire);
          const body=transport==='post-message'?parsed.payload:parsed;
          if(body.version!==1 || typeof body.base64!=='string')throw Error('Expected v1 base64 text');
          const {name,lang}=body;
          const b=Uint8Array.from(atob(body.base64),c=>c.charCodeAt(0));
          window.saves.push({
            keys:Object.keys(body).sort(),name,lang,
            text:!name.endsWith('.png')?new TextDecoder().decode(b):null,
            magic:[...b.slice(0,8)],
            width:b.length>24?new DataView(b.buffer).getUint32(16):0,
            height:b.length>24?new DataView(b.buffer).getUint32(20):0,
          });
          if(window.outcome==='file_exists')throw 'file_exists';
          return window.outcome;
        }};
      },transport);
      await page.route('**/*',async r=>{
        const u=new URL(r.request().url());
        if(u.origin!==origin)return r.abort();
        switch(u.pathname) {
          case '/api/workspace':return r.fulfill({json:fakeWorkspace});
          case '/api/export':return r.fulfill({body:'# Sample only\n',contentType:'text/plain'});
          case '/api/transfer/export':return r.fulfill({json:transfer});
          case '/api/transfer/recovery':return r.fulfill({json:{available:false}});
          case '/api/window/status':return r.fulfill({json:{available:false}});
          case '/api/update/status':return r.fulfill({json:{current_version:'0.6.13'}});
        }
        if(u.pathname.startsWith('/api/'))return r.fulfill({status:404});
        const p=resolve(dist,'.'+(u.pathname==='/'?'/index.html':u.pathname));
        if(!p.startsWith(dist+'/'))return r.abort();
        try{return r.fulfill({body:readFileSync(p),contentType:type[extname(p)]});}
        catch{return r.fulfill({status:404});}
      });
      await page.goto(origin);
      const open=async(format)=>{
        await page.getByRole('button',{name:'Export tree',exact:true}).click();
        await page.locator('[data-export-format="'+format+'"]').click();
      };
      const seen=n=>page.waitForFunction(n=>window.saves.length===n,n);
      const samples=()=>page.evaluate(()=>window.saves);
      await open('markdown');await seen(1);
      await page.locator(".appbar-status .export-delivery-receipt").waitFor();
      assert.match(await page.locator(".appbar-status").innerText(),/File saved/);
      const [markdown]=await samples();
      assert.equal(markdown.name,'GooseDesk - Ветка для теста.md');
      assert.equal(markdown.text,'# Sample only\n');
      await page.evaluate(()=>window.outcome='cancelled');
      await open('png');await seen(2);
      await page.getByRole('status').filter({hasText:'Save cancelled'}).waitFor();
      const full=(await samples())[1];
      assert.deepEqual(full.magic,[137,80,78,71,13,10,26,10]);
      assert.ok(full.width>500&&full.height>350);
      await page.evaluate(()=>window.outcome='saved');
      await open('region');
      const crop=page.locator('.tree-export-preview');
      await crop.waitFor();
      await crop.focus();await page.keyboard.press('ArrowRight');
      await page.locator('[data-export-format=crop-download]').click();
      await seen(3);
      const region=(await samples())[2];
      assert.ok(region.name.endsWith(' (crop).png'));
      assert.ok(region.width<full.width&&region.height<full.height);
      await page.locator('#workspace-transfer-trigger').click();
      await page.getByRole('button',{name:'Download .goosedesk',exact:true}).click();
      await seen(4);
      const work=(await samples())[3];
      assert.equal(work.name,'GooseDesk.goosedesk');
      assert.deepEqual(JSON.parse(work.text),transfer);
      assert.ok((await samples()).every(c=>c.lang==='en'&&c.keys.join()==='base64,lang,name,version'));
      await page.evaluate(()=>window.outcome='cancelled');
      await page.getByRole('button',{name:'Download .goosedesk',exact:true}).click();
      await seen(5);
      const currentTransfer=page.getByRole('dialog');
      const cancelled=currentTransfer.getByRole('status').filter({hasText:'Save cancelled'});
      await cancelled.waitFor();assert.equal(await cancelled.locator('svg').count(),0);
      assert.equal(await currentTransfer.getByText('File saved',{exact:true}).count(),0);
      await page.waitForFunction(()=>document.activeElement?.id==='workspace-transfer-save');
      await page.keyboard.press('Escape');
      await currentTransfer.waitFor({state:'hidden'});
      await page.evaluate(()=>window.outcome='file_exists');
      await open('markdown');await seen(6);
      await page.getByRole('alert').filter({hasText:'That file already exists'}).waitFor();
      assert.equal(await page.locator('.appbar-status .export-delivery-receipt').count(),0);
      assert.deepEqual(downloads,[],'No native save is allowed to fall back silently to the Downloads folder.');
      assert.deepEqual(errors,[]);
      await page.close();
    }
    console.log('PASS: native map Windows/macOS/Linux mock save bridge, both JSON IPC transports with UTF-8/PNG binary/workspace bytes, visible cancellation and file-exists, no path input or fallback browser download.');
  }finally{await browser.close();}
})().catch(error=>{console.error(error);process.exitCode=1;});

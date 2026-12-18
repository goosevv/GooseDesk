// Run with a local Playwright install. No Codex binary, network or user account is used.
const { chromium }=require('playwright');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
(async()=>{
  const browser=await chromium.launch({headless:true,...(process.env.GOOSEDESK_TEST_CHROMIUM?{executablePath:process.env.GOOSEDESK_TEST_CHROMIUM}:{}),args:['--no-sandbox']});
  try{
    for(const lang of ['en','ru','uk']){
      const page=await browser.newPage({locale:lang,viewport:{width:380,height:620}});
      const dir=path.resolve(__dirname,'../codex-review');
      await page.route('http://fixture.local/**',async route=>{
        const name=new URL(route.request().url()).pathname.slice(1);
        if(!['codex-settings.html','codex-settings.css','codex-settings.js','popup-caption.css','popup-caption.js'].includes(name))return route.abort();
        await route.fulfill({status:200,contentType:name.endsWith('.js')?'application/javascript':name.endsWith('.css')?'text/css':'text/html',headers:{'Content-Security-Policy':"default-src 'none'; script-src 'self'; style-src 'self'; connect-src ipc: http://ipc.localhost; frame-src 'none'; form-action 'none'; base-uri 'none'"},body:fs.readFileSync(path.join(dir,name))});
      });
      await page.addInitScript(({lang})=>{
        window.calls=[];window.counter=0;window.modelChanges=[];window.defaultModel=null;
        window.__TAURI_INTERNALS__={invoke:async(cmd,args)=>{
          if(cmd==='codex_popup_caption')return false;
          window.calls.push(cmd);
          const testModels=[{id:'gpt-test',displayName:'<img src=x>',isDefault:true}];
          const snapshot=(status,models=[])=>({default_model:window.defaultModel,lang,dark:lang==='uk',cli:'C:/Codex/codex.exe',cli_version:'1.2',connection:{status,models,truncated:status==='ready'}});
          if(cmd==='codex_settings')return snapshot('unchecked');
          if(cmd==='codex_pick_cli_settings')return null;
          if(cmd==='codex_set_default_model_settings'){
            window.modelChanges.push(args.model);window.defaultModel=args.model;return snapshot('ready',testModels);
          }
          if(cmd!=='codex_connect')throw 'unexpected';
          switch(++window.counter){
            case 1:return snapshot('signed_out');
            case 2:return snapshot('ready',testModels);
            case 3:throw 'private-error-detail@example.org';
            case 4:return snapshot('unsupported');
            default:throw 'cli_not_found';
          }
        }};
      },{lang});
      await page.goto('http://fixture.local/codex-settings.html');
      await page.waitForFunction(()=>!document.querySelector('#connect').disabled);
      assert.deepEqual(await page.evaluate(()=>window.calls),['codex_settings']);
      assert.equal(await page.locator('html').getAttribute('lang'),lang);
      const branchLabels={en:'Open in Codex Desktop',ru:'Открыть в Codex Desktop',uk:'Відкрити в Codex Desktop'};
      const optional={en:'optional',ru:'необязательно',uk:'необов’язково'};
      assert.equal(await page.locator('#desktop-label').textContent(),'Codex Desktop');
      assert.ok((await page.locator('#desktop-guide').textContent()).includes(branchLabels[lang]));
      assert.ok((await page.locator('#client').textContent()).includes(optional[lang]));

      assert.equal(await page.locator('html').evaluate(e=>e.classList.contains('dark')),lang==='uk');
      assert.equal(await page.locator('body').evaluate(e=>e.scrollWidth<=innerWidth),true);
      await page.locator('#pick').click();assert.equal(await page.locator('#error').isVisible(),false);
      await page.locator('#connect').focus();await page.keyboard.press('Enter');
      await page.locator('#sign-in').waitFor();assert.equal(await page.locator('#sign-in').textContent(),'codex login');
      await page.locator('#connect').click();await page.locator('#models-section').waitFor();
      assert.match(await page.locator('li').textContent(),/<img src=x>/);assert.equal(await page.locator('img').count(),0);
      assert.equal(await page.locator('#truncated').isVisible(),true);
      await page.locator('#model-select').selectOption('gpt-test');
      await page.waitForFunction(()=>window.modelChanges.length===1&&!document.querySelector('#model-select').disabled);
      assert.equal(await page.locator('#model-select').inputValue(),'gpt-test');
      await page.locator('#model-select').selectOption('');
      await page.waitForFunction(()=>window.modelChanges.length===2&&!document.querySelector('#model-select').disabled);
      assert.deepEqual(await page.evaluate(()=>window.modelChanges),['gpt-test',null]);
      await page.locator('#connect').click();await page.locator('#error').waitFor();
      assert.doesNotMatch(await page.locator('body').textContent(),/private-error/);
      assert.equal(await page.locator('#models-section').isVisible(),false);
      assert.equal(await page.locator('#status').getAttribute('data-kind'),'unchecked');
      await page.locator('#connect').click();assert.equal(await page.locator('#status').getAttribute('data-kind'),'unsupported');
      await page.locator('#connect').click();await page.locator('#error').waitFor();assert.notEqual((await page.locator('#error').textContent()).length,0);
      assert.equal(await page.locator('#models-section').isVisible(),false);await page.close();
    }
    console.log('PASS: RU/UK/EN · read-only initial load · explicit connect · keyboard · picker cancellation · signed out + ready + unsupported · private error sanitization · text-only model names · light/dark · narrow window');
  }finally{await browser.close()}
})().catch(e=>{console.error(e);process.exitCode=1;});

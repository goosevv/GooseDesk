// Chromium contract for the bundled native review UI. No real Codex or account.
const assert = require('node:assert/strict');
const { createServer } = require('node:http');
const { readFileSync } = require('node:fs');
const { join } = require('node:path');
const { chromium } = require(process.env.GOOSEDESK_TEST_PLAYWRIGHT || 'playwright-core');
const executablePath = process.env.GOOSEDESK_TEST_CHROMIUM;
if (!executablePath) throw new Error('Set GOOSEDESK_TEST_CHROMIUM to a local Chromium executable');

(async()=>{
  const files = { '/codex.html':'text/html','/codex.css':'text/css','/codex.js':'text/javascript' };
  const server=createServer((req,res)=>{
    if (!files[req.url]) {res.writeHead(404);res.end();return;}
    res.writeHead(200,{'Content-Type':files[req.url]+'; charset=utf-8','Content-Security-Policy':"default-src 'none'; style-src 'self'; script-src 'self'; form-action 'none'; base-uri 'none'; frame-src 'none'"});
    res.end(readFileSync(join(__dirname,'../codex-review',req.url)));
  });
  await new Promise(resolve=>server.listen(0,'127.0.0.1',resolve));
  const url=`http://127.0.0.1:${server.address().port}/codex.html`;
  let browser;
  try{
    browser=await chromium.launch({executablePath,headless:true,args:['--no-sandbox','--disable-dev-shm-usage']});
    const plain=await browser.newPage();
    await plain.goto(url);
    await plain.getByRole('alert').waitFor();
    assert.equal(await plain.locator('#form').isVisible(),false);
    await plain.close();
    for (const lang of ['ru','uk','en']){
      const page=await browser.newPage();
      await page.addInitScript(({lang})=>{
        window.calls=[];
        const state={
          lang,dark:lang!=='en',folder:'C:\\Fixture Repo',folder_invalid:false,run_enabled:lang==='en',
          card:{project:'Test Project',tree:'Tree',title:'Card',revision:42,prompt:'Exact prompt “ціль”'},
          previous:[{id:'some-job',session:'12345678-1234-abcd-1234-0123456789ab',model:'mock-nova'},{id:'old-job',session:'12345678-1234-abcd-1234-1123456789ab',model:null}],
          models:lang==='en'?['mock-sol','mock-nova']:[],
          default_model:lang==='en'?'mock-sol':null,busy:false,active_for_card:false,recent:null
        };
        window.__TAURI_INTERNALS__={invoke:async(command,payload)=>{
          window.calls.push([command,payload]);
          if(command==='codex_review'||command==='codex_pick_folder')return state;
          if(command==='codex_set_default_model'){
            if(payload.model!==null&&!state.models.includes(payload.model))throw Error('invalid model');
            state.default_model=payload.model;return state;
          }
          if(command==='codex_prepare')return {ticket:'confirmed-draft',model:payload.draft.previous_job?state.previous.find(job=>job.id===payload.draft.previous_job).model:payload.draft.model};
          if(command==='codex_start'){
            assertTicket(payload);
            state.busy=true;state.active_for_card=true;state.recent='running';return;
          }
          if(command==='codex_cancel'){
            if(payload.job){state.busy=false;state.active_for_card=false;state.recent='cancelled';}
            return;
          }
          throw Error('unknown command');
          function assertTicket(payload){if(payload.ticket!=='confirmed-draft')throw Error('bad ticket');}
        }};
      },{lang});
      await page.goto(url);
      await page.locator('#form').waitFor();
      assert.equal(await page.locator('html').getAttribute('lang'),lang);
      assert.equal(await page.locator('html').evaluate(e=>e.classList.contains('dark')),lang!=='en');
      assert.equal(await page.locator('#prompt').inputValue(),'Exact prompt “ціль”');
      assert.equal(await page.locator('#session').inputValue(),'');
      await page.locator('#pick').click();
      assert.equal(await page.locator('#prompt').inputValue(),'Exact prompt “ціль”');
      if(lang!=='en'){
        assert.equal(await page.locator('#approve').isEnabled(),false);
        assert.equal(await page.locator('#lock').isVisible(),true);
        assert.equal(await page.locator('#model').inputValue(),'');
        assert.equal(await page.locator('#model').isEnabled(),false);
        assert.equal(await page.locator('#model option').count(),1);
        assert.match(await page.locator('#model-hint').textContent(),lang==='ru'?/не подтверждён/:/не підтверджено/);
      } else {
        assert.equal(await page.locator('#model').inputValue(),'mock-sol');
        await page.locator('#model').selectOption('mock-nova');
        const literal='New text\n \$(no-shell) «ціль»';
        await page.locator('#prompt').fill(literal);
        await page.locator('#approve').click();
        await page.getByRole('dialog').waitFor();
        assert.equal(await page.locator('#confirm-prompt').textContent(),literal);
        assert.equal(await page.locator('#confirm-model').textContent(),'Model: mock-nova');
        assert.ok(!(await page.evaluate(()=>window.calls)).some(([name])=>name==='codex_start'));
        await page.keyboard.press('Escape');
        await page.waitForFunction(()=>window.calls.some(([name,payload])=>name==='codex_cancel'&&!payload.job));
        assert.equal(await page.locator('#confirmation').isVisible(),false);
        await page.getByText('Codex settings',{exact:true}).click();
        assert.equal(await page.locator('#default-model').inputValue(),'mock-sol');
        await page.locator('#model').selectOption('mock-sol');
        await page.locator('#default-model').selectOption('mock-nova');
        await page.locator('#save-default').click();
        await page.waitForFunction(()=>document.getElementById('save-default').disabled);
        assert.equal(await page.locator('#model').inputValue(),'mock-sol');
        assert.deepEqual((await page.evaluate(()=>window.calls)).filter(([name])=>name==='codex_set_default_model'),[['codex_set_default_model',{model:'mock-nova'}]]);
        await page.locator('#session').selectOption('old-job');
        assert.equal(await page.locator('#model').isEnabled(),false);
        assert.equal(await page.locator('#model').inputValue(),'');
        await page.locator('#session').selectOption('some-job');
        assert.equal(await page.locator('#model').isEnabled(),false);
        assert.equal(await page.locator('#model').inputValue(),'mock-nova');
        await page.locator('#approve').click();
        assert.equal(await page.locator('#confirm-model').textContent(),'Model: mock-nova');
        await page.locator('#start').click();
        await page.locator('#halt').waitFor();
        const prepared=(await page.evaluate(()=>window.calls)).filter(([name])=>name==='codex_prepare').map(([,payload])=>payload.draft);
        assert.deepEqual(prepared,[{revision:42,prompt:literal,previous_job:null,model:'mock-nova'},{revision:42,prompt:literal,previous_job:'some-job',model:null}]);
        await page.locator('#halt').click();
        await page.waitForFunction(()=>document.getElementById('status').textContent==='Task stopped.');
      }
      await page.close();
    }
    console.log('Bundled review: plain browser, RU/UK/EN, no verified inventory, model default/override/confirmation, saved resume model, cancel: PASS');
  }finally{
    if(browser)await browser.close();
    server.closeAllConnections();server.close();
  }
})().catch(error=>{console.error(error);process.exitCode=1;});

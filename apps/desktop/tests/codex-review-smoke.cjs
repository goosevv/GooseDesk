// Browser contract only: no native Codex, CLI process, account, or project data.
const assert = require('node:assert/strict');
const { createServer } = require('node:http');
const { readFileSync } = require('node:fs');
const { join } = require('node:path');
const { chromium } = require(process.env.GOOSEDESK_TEST_PLAYWRIGHT || 'playwright-core');

(async () => {
  const types={'/codex.html':'text/html','/codex.css':'text/css','/codex.js':'text/javascript'};
  const server=createServer((req,res)=>{
    if (!types[req.url]) {res.writeHead(404).end();return;}
    res.writeHead(200,{'Content-Type':types[req.url]+'; charset=utf-8',
      'Content-Security-Policy':"default-src 'none'; style-src 'self'; script-src 'self'; form-action 'none'; base-uri 'none'; frame-src 'none'"});
    res.end(readFileSync(join(__dirname,'../codex-review',req.url)));
  });
  await new Promise(resolve=>server.listen(0,'127.0.0.1',resolve));
  const url='http://127.0.0.1:'+server.address().port+'/codex.html';
  let browser;
  try {
    const helper=process.env.GOOSEDESK_TEST_CHROMIUM_HELPER &&
      (await import(process.env.GOOSEDESK_TEST_CHROMIUM_HELPER)).default;
    browser=await chromium.launch({headless:true,args:['--no-sandbox','--disable-dev-shm-usage'],
      executablePath:helper?await helper.executablePath():process.env.GOOSEDESK_TEST_CHROMIUM});
    const plain=await browser.newPage();
    await plain.goto(url); await plain.getByRole('alert').waitFor();
    assert.equal(await plain.locator('#form').isVisible(),false);
    await plain.close();

    for (const lang of ['ru','uk','en']) {
      const page=await browser.newPage();
      page.setDefaultTimeout(5000);
      const errors=[]; page.on('pageerror',e=>errors.push(e.message));
      await page.addInitScript(({lang})=>{
        window.calls=[];
        const signedIn=lang==='en';
        const state={
          lang,dark:lang!=='en',folder:'C:\\Fixture Project',folder_invalid:false,run_enabled:signedIn,
          cli:signedIn?'C:\\Verified Package\\bin\\codex.exe':null,cli_version:'0.179.0',
          models:signedIn?['mock-sol','mock-nova']:[],default_model:signedIn?'mock-sol':null,
          card:{project:'Test Project',tree:'Tree',title:'Card',revision:42,prompt:'Initial “тест”'},
          busy:false
        };
        let approved;
        window.__TAURI_INTERNALS__={invoke:async(command,args)=>{
          window.calls.push([command,args]);
          if(command==='codex_review'||command==='codex_pick_folder') return state;
          if(command==='codex_prepare'){
            if(!signedIn) throw 'runner_unavailable';
            approved=args.draft.prompt;
            return {ticket:'fixture-ticket',model:args.draft.use_cli_model?null:args.draft.model||state.default_model};
          }
          if(command==='codex_cancel') {approved=undefined;return;}
          if(command==='codex_start'){
            if(args.ticket!=='fixture-ticket'||!approved) throw 'review_changed';
            return approved;
          }
          throw Error('Unknown command');
        }};
      },{lang});
      await page.goto(url);
      await page.locator('#form').waitFor();
      assert.equal(await page.locator('html').getAttribute('lang'),lang);
      assert.equal(await page.locator('html').evaluate(e=>e.classList.contains('dark')),lang!=='en');
      assert.equal(await page.locator('#prompt').inputValue(),'Initial “тест”');
      await page.locator('#pick').click();
      assert.equal(await page.locator('#prompt').inputValue(),'Initial “тест”');

      if (lang!=='en') {
        assert.equal(await page.locator('#approve').isEnabled(),false);
        await page.locator('#select-draft').click();
        assert.equal(await page.locator('#prompt').evaluate(el=>el.selectionEnd-el.selectionStart),'Initial “тест”'.length);
        assert.equal(await page.locator('#handoff').isVisible(),false);
      } else {
        const literal='Literal <strong>none</strong> & Unicode «ціль»\nnext line';
        await page.locator('#prompt').fill(literal);
        await page.locator('#task-model').selectOption('mock-nova');
        await page.locator('#approve').click();
        await page.getByRole('dialog').waitFor();
        assert.equal(await page.locator('#confirm-prompt').textContent(),literal);
        assert.match(await page.locator('#confirm-model').textContent(),/mock-nova/);
        assert.match(await page.getByRole('dialog').textContent(),/does not submit/i);
        assert.ok(!(await page.evaluate(()=>window.calls)).some(([type])=>type==='codex_start'));
        await page.keyboard.press('Escape');
        await page.waitForFunction(()=>window.calls.some(([type])=>type==='codex_cancel'));
        await page.locator('#task-model').selectOption(':cli');
        await page.locator('#approve').click();
        assert.match(await page.locator('#confirm-model').textContent(),/Codex CLI settings/);
        await page.locator('#start').click();
        await page.locator('#handoff').waitFor();
        assert.equal(await page.locator('#reviewed-prompt').inputValue(),literal);
        assert.equal(await page.locator('#reviewed-prompt').getAttribute('readonly'),'');
        assert.match(await page.locator('#handoff').textContent(),/send it yourself/i);
        const history=await page.evaluate(()=>window.calls);
        assert.deepEqual(history.filter(([type])=>type==='codex_start'),[['codex_start',{ticket:'fixture-ticket'}]]);
        assert.deepEqual(history.filter(([type])=>type==='codex_prepare')[1][1],
          {draft:{revision:42,prompt:literal,model:null,previous_job:null,use_cli_model:true}});
      }
      assert.deepEqual(errors,[]);
      await page.close();
    }
    console.log("PASS: RU/UK/EN, plain browser blocked, disconnected draft copy, explicit cancel, one confirmed handoff, only the unchanged reviewed text is shown.");
  } finally {
    if(browser) await browser.close();
    server.closeAllConnections(); server.close();
  }
})().catch(error=>{console.error(error);process.exitCode=1;});

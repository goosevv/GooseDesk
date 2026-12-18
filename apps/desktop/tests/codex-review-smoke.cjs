// Browser contract only: no native Codex, CLI process, account, or project data.
const assert = require('node:assert/strict');
const { createServer } = require('node:http');
const { readFileSync } = require('node:fs');
const { join } = require('node:path');
const { chromium } = require(process.env.GOOSEDESK_TEST_PLAYWRIGHT || 'playwright-core');

(async () => {
  const types={'/codex.html':'text/html','/codex.css':'text/css','/codex.js':'text/javascript','/popup-caption.css':'text/css','/popup-caption.js':'text/javascript'};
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

    const seeded=JSON.stringify({title:'Кодревью 18.12',task:'Проверь окна и обновление.\nОтдельно проверь обе темы.'},null,2);
    for (const shell of [null,'macos','linux']) for (const provider of ['codex','claude']) for (const lang of ['ru','uk','en']) {
      const page=await browser.newPage({viewport:{width:520,height:490}});
      page.setDefaultTimeout(5000);
      const errors=[]; page.on('pageerror',e=>errors.push(e.message));
      await page.addInitScript(({lang,seeded,provider,shell})=>{
        window.calls=[];
        if(shell) Object.defineProperty(window,'__GOOSEDESK_UNIX_PROVIDER_REVIEW',{value:true});
        const signedIn=lang==='en';
        const state={
          provider,shell,lang,dark:lang!=='en',folder:null,folder_invalid:false,run_enabled:signedIn,
          cli:signedIn?'C:\\Verified Package\\bin\\codex.exe':null,cli_version:'0.179.0',
          models:signedIn?['mock-sol','mock-nova']:[],default_model:signedIn?'mock-sol':null,
          card:{project:'Test Project',tree:'Tree',title:'Card',revision:42,prompt:seeded},
          busy:false
        };
        let approved;
        window.linkFailure = '';
        window.__TAURI_INTERNALS__={invoke:async(command,args)=>{
          if(command==='codex_popup_caption'&&!shell)return false;
          window.calls.push([command,args]);
          if(command==='codex_review') return state;
          if(command==='codex_pick_folder') {state.folder='C:\\Fixture Project';return state;}
          if(command==='codex_prepare_desktop'){
            const {revision,prompt,folder_only}=args.draft;
            if(revision!==state.card.revision) throw 'review_changed';
            if(!folder_only && prompt.length>1000) throw 'desktop_link_too_long';
            approved={prompt,status:folder_only?'folder_opened':'draft_opened'};
            return {ticket:'desktop-ticket',folder_only};
          }
          if(command==='codex_start_desktop'){
            if(args.ticket!=='desktop-ticket'||!approved) throw 'review_changed';
            if (window.linkFailure) throw window.linkFailure;
            return {status:approved.status};
          }
          if(command==='codex_prepare'){
            if(!signedIn) throw 'runner_unavailable';
            approved={prompt:args.draft.prompt};
            return {ticket:'fixture-ticket',model:args.draft.use_cli_model?null:args.draft.model||state.default_model};
          }
          if(command==='codex_cancel') {approved=undefined;return;}
          if(command==='codex_start'){
            if(args.ticket!=='fixture-ticket'||!approved) throw 'review_changed';
            return approved.prompt;
          }
          throw Error('Unknown command');
        }};
      },{lang,seeded,provider,shell});
      await page.goto(url);
      await page.locator('#form').waitFor();
      assert.equal(await page.locator('html').getAttribute('lang'),lang);
      assert.equal(await page.locator('html').evaluate(e=>e.classList.contains('dark')),lang!=='en');
      assert.equal(await page.locator('#prompt').inputValue(),seeded);
      const selectTarget=(target)=>page.locator('input[name=codex-target][value='+target+']').evaluate(e=>e.click());
      assert.equal(await page.locator('input[value=desktop]').isChecked(),true);
      assert.match(await page.locator('#folder-guide').textContent(),shell?/(Git-репозиторій|Git-репозиторий|Git repository)/:/\.git[\s\S]*git init/);
      assert.equal(await page.locator('#cli-options').isVisible(),false);
      assert.equal(await page.locator('#approve').isEnabled(),false);
      await page.locator('#pick').click();
      assert.equal(await page.locator('#prompt').inputValue(),seeded);
      assert.equal(await page.locator('#approve').isEnabled(),true);
      assert.equal(await page.locator('body').evaluate(e=>e.scrollWidth<=innerWidth),true);
      await page.locator('#approve').click();
      await page.getByRole('dialog').waitFor();
      assert.equal(await page.locator('#confirm-prompt').textContent(),seeded);
      assert.deepEqual(await page.evaluate(()=>window.calls.filter(([type])=>type==='codex_prepare_desktop').at(-1)[1]),
        {draft:{provider,revision:42,prompt:seeded,folder_only:false}});
      await page.keyboard.press('Escape');
      await page.waitForFunction(()=>window.calls.some(([type])=>type==='codex_cancel'));

      const clean='Literal <strong>none</strong> & Unicode «ціль»\nnext line';
      await page.locator('#prompt').fill(clean);
      await page.locator('#approve').click();
      await page.getByRole('dialog').waitFor();
      assert.equal(await page.locator('#confirm-prompt').textContent(),clean);
      assert.equal(await page.locator('#confirm-prompt strong').count(),0);
      assert.equal(await page.locator('#confirm-model').isVisible(),false);
      assert.deepEqual(await page.evaluate(()=>window.calls.filter(([type])=>type==='codex_prepare_desktop').at(-1)[1]),
        {draft:{provider,revision:42,prompt:clean,folder_only:false}});
      assert.ok(!(await page.evaluate(()=>window.calls)).some(([type])=>type==='codex_start_desktop'));
      await page.keyboard.press('Escape');
      await page.waitForFunction(()=>window.calls.filter(([type])=>type==='codex_cancel').length===2);
      await page.locator('#approve').click();
      await page.locator('#start').click();
      await page.locator('#handoff').waitFor();
      assert.equal(await page.locator('#reviewed-prompt').inputValue(),clean);
      assert.deepEqual(await page.evaluate(()=>window.calls.filter(([type])=>type==='codex_start_desktop')),
        [['codex_start_desktop',{ticket:'desktop-ticket'}]]);
      assert.equal(await page.locator('#folder-only').isVisible(),false);
      if (lang==='en') {
        const long='🍃'.repeat(700);
        await page.locator('#prompt').fill(long);
        await page.locator('#approve').click();
        await page.locator('#folder-only').waitFor();
        assert.equal(await page.getByRole('dialog').isVisible(),false);
        await page.locator('#folder-only').click();
        await page.getByRole('dialog').waitFor();
        assert.match(await page.getByRole('dialog').textContent(),/receives only the folder/);
        assert.deepEqual(await page.evaluate(()=>window.calls.filter(([type])=>type==='codex_prepare_desktop').at(-1)[1]),
          {draft:{provider,revision:42,prompt:long,folder_only:true}});
        await page.locator('#start').click();
        await page.locator('#handoff').waitFor();
        assert.match(await page.locator('#handoff').textContent(),/send it yourself/i);
        assert.equal(await page.locator('#reviewed-prompt').inputValue(),long);
        await page.evaluate(()=>{window.linkFailure='desktop_unavailable'});
        await page.locator('#prompt').fill(clean);
        await page.locator('#approve').click();
        await page.locator('#start').click();
        await page.getByRole('alert').waitFor();
        assert.match(await page.getByRole('alert').textContent(),provider==='claude'?/No Claude Code link handler/:shell?/official Codex Desktop app was not found/:/Windows found no/);
        assert.equal(await page.locator('#handoff').isVisible(),false);
        assert.ok(!(await page.evaluate(()=>window.calls)).some(([type])=>type==='codex_start'));
      }
      if(shell) {
        assert.equal(await page.locator('.target-picker').isVisible(),false);
        assert.equal(await page.locator('#cli-options').isVisible(),false);
        assert.equal(await page.locator('#popup-caption').isVisible(),false);
        assert.equal(await page.title(),'GooseDesk · '+(provider==='claude'?'Claude Code':'Codex'));
        assert.ok(!(await page.evaluate(()=>window.calls)).some(([type])=>['codex_prepare','codex_start','codex_popup_caption'].includes(type)));
        await page.locator('#select-draft').click();
        if(shell==='macos') assert.match(await page.locator('#status').textContent(),/⌘C/);
        assert.deepEqual(errors,[]);
        await page.close();
        continue;
      }
      if (provider==='claude') {
        assert.equal(await page.locator('.target-picker').isVisible(),false);
        assert.equal(await page.locator('#cli-options').isVisible(),false);
        assert.equal(await page.title(),'GooseDesk · Claude Code');
        assert.equal(await page.locator('.popup-caption-context').textContent(),'Claude Code');
        assert.match(await page.locator('h1').textContent(),/Claude Code/);
        assert.ok(!(await page.evaluate(()=>window.calls)).some(([type])=>['codex_prepare','codex_start'].includes(type)));
        assert.deepEqual(errors,[]);
        await page.close();
        continue;
      }
      await selectTarget('cli');
      assert.equal(await page.locator('#cli-options').isVisible(),true);
      await page.locator('#prompt').fill(seeded);

      if (lang!=='en') {
        assert.equal(await page.locator('#approve').isEnabled(),false);
        await page.locator('#select-draft').click();
        assert.equal(await page.locator('#prompt').evaluate(el=>el.selectionEnd-el.selectionStart),seeded.length);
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
        await page.waitForFunction(()=>window.calls.filter(([type])=>type==='codex_cancel').length===3);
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
    const missing=await browser.newPage();
    await missing.addInitScript(()=>{
      Object.defineProperty(window,'__GOOSEDESK_UNIX_PROVIDER_REVIEW',{value:true});
      window.calls=[];
      window.__TAURI_INTERNALS__={invoke:async(command)=>{
        window.calls.push(command);
        if(command==='codex_review') return {provider:'claude',shell:'macos',lang:'en',dark:false,folder:'/opt/example',
          folder_invalid:false,desktop_available:false,card:{title:'Draft',project:'P',tree:'T',prompt:'Exact draft',revision:7}};
        throw Error('Unexpected native operation');
      }};
    });
    await missing.goto(url);
    await missing.locator('#form').waitFor();
    assert.match(await missing.locator('#lock').textContent(),/No Claude Code link handler was found/);
    assert.equal(await missing.locator('#approve').isEnabled(),false);
    await missing.locator('#select-draft').click();
    assert.match(await missing.locator('#status').textContent(),/⌘C/);
    assert.deepEqual(await missing.evaluate(()=>window.calls),['codex_review']);
    await missing.close();
    console.log('PASS: Windows + POSIX reviews, Codex + Claude × RU/UK/EN, provider-specific popup and caption, no ambient launch, plain text, cancel, confirmed draft, complete oversized fallback, missing handler; Codex CLI unchanged.');
  } finally {
    if(browser) await browser.close();
    server.closeAllConnections(); server.close();
  }
})().catch(error=>{console.error(error);process.exitCode=1;});

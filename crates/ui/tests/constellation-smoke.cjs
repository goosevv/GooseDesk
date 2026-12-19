// Checks the real browser bundle + a disposable local Rust workspace.
const assert = require('node:assert/strict');
const { spawn } = require('node:child_process');
const { once } = require('node:events');
const { mkdirSync, mkdtempSync, rmSync } = require('node:fs');
const { tmpdir } = require('node:os');
const { join, resolve } = require('node:path');
const { chromium } = require(process.env.GOOSEDESK_TEST_PLAYWRIGHT || 'playwright');

const root = resolve(__dirname, '../../..');
const dir = mkdtempSync(join(tmpdir(), 'goosedesk-constellation-'));
const executable = process.env.GOOSEDESK_TEST_EXE
  || join(root, 'target/debug', process.platform === 'win32' ? 'goosedesk-server.exe' : 'goosedesk-server');
const output = process.env.GOOSEDESK_TEST_SCREENSHOTS;
const server = spawn(executable, [], {
  cwd: root,
  env: {
    ...process.env,
    GOOSEDESK_PORT: '0',
    GOOSEDESK_DB_PATH: join(dir, 'constellation.sqlite'),
    GOOSEDESK_WEB_DIR: process.env.GOOSEDESK_TEST_WEB || join(root, 'crates/ui/dist'),
    GOOSEDESK_SEED_DEMO: '0',
  },
  stdio: ['ignore', 'pipe', 'inherit'],
});
const card = (id, title, status, target) => ({
  id, title, status, kind: 'task', parent_id: null,
  ...(target ? { linked_project_id: target } : {}),
});
const project = (id, title, nodes=[]) => ({ id, title, trees: [{id: 'map-' + id, title: 'План', nodes }] });
const seed = { revision: 0, projects: [
  project('desk', 'GooseDesk', [
    card('desk-regression', 'Регрессия релиза', 'doing','qa'),
    card('desk-run', 'Ночной прогон', 'done','qa'),
    card('desk-backlog', 'Выпустить релиз', 'todo'),
  ]),
  project('qa', 'GooseQA', [card('qa-tv', 'Проверки ТВ','doing','tv')]),
  project('tv', 'GooseTV', [card('tv-check','Проверить субтитры','frozen')]),
  project('voice', 'UAILA'),
  project('home', 'Дом на двоих'),
]};
(async()=>{
  let browser;
  try {
    const [line] = await once(server.stdout,'data',{signal: AbortSignal.timeout(8000)});
    const url = String(line).match(/http:\/\/127\.0\.0\.1:\d+/)?.[0];
    assert.ok(url,String(line));
    browser=await chromium.launch({headless:true,executablePath:process.env.GOOSEDESK_TEST_CHROMIUM});
    const empty=await browser.newPage();
    await empty.goto(url);
    await empty.locator('.constellation-trigger').click();
    await empty.locator('.constellation-empty button').click();
    await empty.getByRole('dialog').waitFor();
    await empty.getByRole('dialog').getByRole('button',{name:'Отмена',exact:true}).click();
    await empty.getByRole('dialog').waitFor({state:'hidden'});
    await empty.close();
    const res = await fetch(url+'/api/workspace', {
      method:'PUT', headers:{'Content-Type':'application/json'}, body:JSON.stringify(seed),
    });
    assert.ok(res.ok,await res.text());
    const before=await fetch(url+'/api/workspace').then(r=>r.json());
    if(output)mkdirSync(output,{recursive:true});
    for(const [lang,theme,heading] of [['ru','dark','Карта проектов'],['uk','light','Карта проєктів'],['en','dark','All projects map']]){
      const page=await browser.newPage({viewport:{width:1366,height:865},reducedMotion:'reduce'});
      page.setDefaultTimeout(20000);
      const errors=[]; page.on('pageerror',err=> { errors.push(err.message); console.error(err.stack || err.message); });
      page.on('crash',()=> console.error('Chromium target crashed'));
      await page.addInitScript(({lang,theme})=>{
        localStorage.setItem('goosedesk.lang',lang);
        localStorage.setItem('goosedesk.theme',theme);
      },{lang,theme});
      await page.goto(url);
      const trigger=page.locator('.constellation-trigger');
      const card=(id)=>page.locator('.constellation-card[data-project-map-id="'+id+'"]');
      const edge=(from,to)=>page.locator('.constellation-edge[data-project-from="'+from+'"][data-project-to="'+to+'"]');
      const footer=page.locator('.constellation-inspector');
      await trigger.click();
      await page.getByRole('heading',{name:heading,exact:true}).waitFor();
      assert.equal(await page.locator('.canvas-map').count(),0,'Task map must unmount');
      assert.equal(await trigger.getAttribute('aria-current'),'page');
      assert.equal(await page.locator('.project-link[aria-current="page"]').count(),0,'single current page');
      assert.equal(await page.locator('.constellation-card').count(),5,'includes isolated projects');
      assert.equal(await page.locator('.constellation-edge').count(),2,'one directed edge per actual pair');
      assert.equal(await edge('desk','qa').count(),1);
      assert.equal(await edge('qa','tv').count(),1);
      assert.equal(await edge('qa','desk').count(),0);
      await card('desk').click();
      await footer.getByText('Регрессия релиза',{exact:true}).waitFor();
      assert.ok(await footer.getByText('Ночной прогон',{exact:true}).isVisible(),'both source cards');
      assert.equal(await footer.locator('[data-status="doing"]').count(),1,'selected status shown');
      assert.ok((await edge('desk','qa').getAttribute('class')).includes('constellation-edge-hot'));
      assert.ok((await edge('qa','tv').getAttribute('class')).includes('constellation-edge-muted'));
      if(output && lang!=='en') {
        await page.mouse.move(970,267);
        await page.screenshot({path:join(output,'constellation-'+theme+'.png')});
      }
      await page.keyboard.press('Escape');
      assert.equal(await page.locator('.constellation-card[aria-pressed=true]').count(),0);
      await card('home').click();
      assert.equal(await footer.locator('.constellation-direction').count(),0,'isolated card stays isolated');

      if(lang==='ru'){
        const layer=page.locator('.constellation-world');
        const surface=await page.locator('.constellation-viewport').boundingBox();
        const beforePan=await layer.getAttribute('style');
        await page.mouse.move(surface.x+32,surface.y+37);
        await page.mouse.down();
        await page.mouse.move(surface.x+112,surface.y+74,{steps:9});
        await page.mouse.up();
        assert.notEqual(await layer.getAttribute('style'),beforePan,'background drag pans');
        const beforeWheel=await page.locator('.constellation-zoom .zoom-number').innerText();
        await page.mouse.wheel(0,-150);
        await page.waitForFunction(before=>document.querySelector('.constellation-zoom .zoom-number')?.textContent!==before,beforeWheel);
        await page.locator('.constellation-fit').click();
        const old=await card('home').getAttribute('style');
        const p=await card('home').boundingBox();
        await page.mouse.move(p.x+p.width/2,p.y+p.height/2);
        await page.mouse.down();
        await page.mouse.move(p.x+p.width/2+105,p.y+p.height/2-3,{steps:9});
        await page.mouse.up();
        const moved=await card('home').getAttribute('style');
        assert.notEqual(moved,old,'moving a project updates local position');
        const saved=await page.evaluate(()=>JSON.parse(localStorage.getItem('goosedesk.project-map.positions.v1')));
        assert.ok(saved.home);
        await page.reload(); await trigger.click();
        assert.equal(await card('home').getAttribute('style'),moved,'layout survives reload');
        await page.locator('.constellation-reset').click();
        assert.equal(await card('home').getAttribute('style'),old,'reset restores default');
      }

      await card('tv').focus();
      await page.keyboard.press('Enter');
      await page.getByRole('heading',{name:'GooseTV',exact:true}).waitFor();
      assert.equal(await page.locator('.constellation').count(),0);
      assert.equal(await page.locator('#project-row-tv').getAttribute('aria-current'),'page');
      assert.deepEqual(errors,[],lang+' browser errors');
      await page.close();
    }
    assert.deepEqual(await fetch(url+'/api/workspace').then(r=>r.json()),before,'map did not write workspace');
    console.log('Constellation PASS: real directed pairs, all projects, provenance, statuses, Escape and Enter, pan/zoom/Fit, local positions/reload/reset, RU/UK/EN and no workspace writes.');
  } finally {
    if(browser)await browser.close();
    if(server.exitCode===null && server.signalCode===null){
      const exited=once(server,'exit');server.kill();await exited;
    }
    rmSync(dir,{recursive:true,force:true});
  }
})().catch(err=>{console.error(err);process.exitCode=1;});

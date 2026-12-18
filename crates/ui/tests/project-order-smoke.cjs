// Real native Rust API/SQLite, two Chromium profiles; pass GOOSEDESK_TEST_EXE and GOOSEDESK_TEST_WEB.
const assert = require('node:assert/strict');
const { spawn } = require('node:child_process');
const { once } = require('node:events');
const { mkdtempSync, rmSync } = require('node:fs');
const { tmpdir } = require('node:os');
const { join, resolve } = require('node:path');
const { chromium } = require(process.env.GOOSEDESK_TEST_PLAYWRIGHT || 'playwright');
const root = resolve(__dirname, '../../..');
const temp = mkdtempSync(join(tmpdir(), 'goosedesk-project-order-'));
const exe = process.env.GOOSEDESK_TEST_EXE || join(root, 'target/debug/goosedesk-server');
const web = process.env.GOOSEDESK_TEST_WEB || join(root, 'crates/ui/dist');
const db1 = join(temp, 'first.sqlite'), db2 = join(temp, 'second.sqlite');
const servers = [];
function start(db) {
  const child = spawn(exe, [], {cwd:root, env:{...process.env,
    GOOSEDESK_PORT:'0', GOOSEDESK_DB_PATH:db, GOOSEDESK_WEB_DIR:web, GOOSEDESK_SEED_DEMO:'0',
  },stdio:['ignore','pipe','inherit']});
  servers.push(child);
  return new Promise((ok, fail) => {
    const t=setTimeout(()=>fail(Error('Server did not start')),6000);
    child.stdout.on('data',b=>{
      const u=b.toString().match(/http:\/\/127\.0\.0\.1:\d+/);
      if (u) { clearTimeout(t); ok({url:u[0],child}); }
    });
    child.once('error',e=>{clearTimeout(t);fail(e);});
  });
}
async function stop(child) {
  if(child.exitCode!==null || child.signalCode!==null)return;
  const died=once(child,'exit'); child.kill(); await died;
}
const opts = {viewport:{width:1240,height:780},acceptDownloads:true,reducedMotion:'reduce'};
const node=(id,title)=>({id,title,kind:'task', status:'todo', parent_id:null, notes:'',next_step:''});
const tree=(id,title,nodes)=>({id,title,nodes});
const fixture={revision:0,projects:[
  {id:'a',title:'First project',trees:[tree('ta','Outstanding',[node('aa','Task A')]),tree('ta-more','Selected tree',[node('a-select','Selected node')])]},
  {id:'b',title:'Identical titles',trees:[tree('tb','One tree',[node('bb','Task B')])]},
  {id:'c',title:'Identical titles',trees:[tree('tc','Other tree',[node('cc','Task C')])]},
  {id:'d',title:'Last project',trees:[tree('td','Last tree',[node('dd','Task D')])]},
]};
const ids=ws=>ws.projects.map(p=>p.id);
const row=(page,id)=>page.locator('#project-row-'+id);
const grip=(page,id)=>page.locator('#project-grip-'+id);
const W=async page=>await page.request.get('/api/workspace').then(r=>r.json());
const assertVisibleOrder=async(page, expected)=>{
  await page.waitForFunction(expected=>Array.from(document.querySelectorAll('.project-order-row>.project-link')).map(e=>e.id.slice('project-row-'.length)).join(',')===expected.join(','), expected);
  assert.deepEqual(ids(await W(page)),expected);
};
const focus=async(page,id)=>await page.waitForFunction(id=>document.activeElement?.id===id,id);
const expect=(page,id)=>focus(page,'project-row-'+id);
const make_en=async context=>await context.addInitScript(()=>localStorage.setItem('goosedesk.lang','en'));
async function dragTo(page, source, target, side='before') {
  const g=await grip(page,source).boundingBox(), t=await row(page,target).boundingBox();
  await page.mouse.move(g.x+g.width/2,g.y+g.height/2);
  await page.mouse.down();
  await page.mouse.move(t.x+t.width*.65,t.y+t.height*(side==='before'?.22:.82),{steps:7});
}
(async()=>{
  const first=await start(db1);
  const launch={};
  if(process.env.GOOSEDESK_TEST_CHROMIUM_HELPER){
    const helper=(await import(process.env.GOOSEDESK_TEST_CHROMIUM_HELPER)).default;
    Object.assign(launch,{executablePath:await helper.executablePath(),args:helper.args});
  } else if(process.env.GOOSEDESK_TEST_CHROMIUM){
    launch.executablePath=process.env.GOOSEDESK_TEST_CHROMIUM;
  }
  const browser=await chromium.launch(launch);
  const errors=[];
  try {
    const c1=await browser.newContext({...opts,baseURL:first.url});
    await make_en(c1);
    const page=await c1.newPage();
    page.setDefaultTimeout(7000);
    page.on('pageerror',e=>errors.push(String(e)));
    const result=await page.request.put('/api/workspace',{data:fixture});
    assert.equal(result.status(),200);
    await page.goto(first.url);
    await assertVisibleOrder(page,['a','b','c','d']);
    assert.equal((await row(page,'a').innerText()).trim(),'First project','the sidebar must not show the two-tree count');
    assert.equal((await row(page,'b').innerText()).trim(),'Identical titles','the sidebar must not show the one-tree count');
    assert.equal(await grip(page,'a').isVisible(),true,'the reorder handle must remain available');
    await page.getByRole('combobox',{name:'Tree',exact:true}).selectOption('ta-more');
    await page.locator('#canvas-node-a-select').click();
    const active=async()=>{
      assert.equal(await row(page,'a').getAttribute('aria-current'),'page');
      assert.equal(await page.getByRole('combobox',{name:'Tree',exact:true}).inputValue(),'ta-more');
      await page.locator('#canvas-node-a-select.selected').waitFor();
    };
    await active();

    const clean=await W(page);
    await dragTo(page,'d','a');
    await page.locator('.project-order-row[data-order-edge=before]').filter({has:row(page,'a')}).waitFor();
    await page.keyboard.press('Escape');
    await page.mouse.up();
    assert.deepEqual(await W(page),clean);
    await dragTo(page,'d','a');
    await page.mouse.move(480,250);
    await page.mouse.up();
    assert.deepEqual(await W(page),clean);
    await grip(page,'d').click(); // Clicking a grip neither selects nor writes.
    await active();
    assert.deepEqual(await W(page),clean);
    // Native pointer drag, top then bottom, middle; same parent/root selection stays.
    await dragTo(page,'d','a');
    await page.mouse.up();
    await assertVisibleOrder(page,['d','a','b','c']);
    await expect(page,'d');
    await active();
    await dragTo(page,'d','c','after');
    await page.locator('.project-order-row[data-order-edge=after]').filter({has:row(page,'c')}).waitFor();
    await page.mouse.up();
    await assertVisibleOrder(page,['a','b','c','d']);
    await dragTo(page,'b','c','after');
    await page.mouse.up();
    await assertVisibleOrder(page,['a','c','b','d']);
    await active();

    const rank=await W(page);
    assert.equal(rank.revision,clean.revision+3);
    for(const original of clean.projects) assert.deepEqual(rank.projects.find(p=>p.id===original.id),original);
    await row(page,'a').press('Alt+ArrowUp'); // Boundary is a no-op.
    assert.deepEqual(await W(page),rank);
    await row(page,'d').press('Alt+ArrowUp');
    await assertVisibleOrder(page,['a','c','d','b']);
    await expect(page,'d');
    await row(page,'b').press('Shift+F10');
    const menu=page.getByRole('menu',{name:'Project actions'});
    await menu.waitFor();
    assert.equal(await menu.getByRole('menuitem',{name:'Move down',exact:true}).count(),0);
    await focus(page,'project-menu-0');
    await page.keyboard.press('ArrowDown');
    await focus(page,'project-menu-links');
    await page.keyboard.press('ArrowDown');
    await focus(page,'project-menu-up');
    await page.keyboard.press('Enter');
    await assertVisibleOrder(page,['a','c','b','d']);
    await expect(page,'b');
    await page.getByRole('button',{name:'Undo',exact:true}).click();
    await assertVisibleOrder(page,['a','c','d','b']);
    await active();

    await row(page,'b').press('Shift+F10');
    await menu.getByRole('menuitem',{name:'Delete project',exact:true}).click();
    const confirm=page.getByRole('dialog',{name:'Delete project',exact:true});
    await confirm.waitFor();
    await page.locator('#project-grip-b.project-order-blocked').waitFor();
    const unchanged=await W(page);
    await row(page,'b').press('Alt+ArrowUp');
    assert.deepEqual(await W(page),unchanged);
    await confirm.getByRole('button',{name:'Cancel',exact:true}).click();

    // A real AI preview must not be closed or applied by a reorder shortcut.
    await page.getByRole('button',{name:'For AI',exact:true}).click();
    const drawer=page.locator('aside.ai');
    await drawer.getByRole('button',{name:'Paste changes',exact:true}).click();
    await drawer.locator('textarea').fill(JSON.stringify({
      base_revision:unchanged.revision,project_id:'a',tree_id:'ta-more',
      operations:[{op:'update',id:'a-select',notes:'Preview only'}],
    }));
    await drawer.getByRole('button',{name:'Preview',exact:true}).click();
    const banner=page.locator('.preview-banner');
    await banner.waitFor();
    await page.locator('#project-grip-b.project-order-blocked').waitFor();
    await row(page,'b').press('Alt+ArrowUp');
    assert.deepEqual(await W(page),unchanged);
    assert.ok(await banner.isVisible());
    await drawer.getByRole('button',{name:'Close',exact:true}).click();

    // Competing local edits between gesture and drop may not be overwritten.
    await dragTo(page,'b','c');
    const newer=structuredClone(await W(page));
    newer.projects[0].trees[0].nodes[0].notes='Changed in another window';
    const write=await page.request.put('/api/workspace',{data:newer});
    assert.equal(write.status(),200);
    const committed=await write.json();
    await page.mouse.up();
    await page.getByRole('alert').filter({hasText:'workspace changed'}).waitFor();
    assert.deepEqual(await W(page),committed);
    await page.getByRole('button',{name:'Retry',exact:true}).click();
    await assertVisibleOrder(page,['a','c','d','b']);

    // Export the real file, restart the first database, and import through a separate profile.
    await page.locator('#workspace-transfer-trigger').click();
    const transfer=page.getByRole('dialog');
    const downloadPromise=page.waitForEvent('download');
    await transfer.getByRole('button',{name:'Download .goosedesk',exact:true}).click();
    const archive=join(temp,'ordered.goosedesk');
    await (await downloadPromise).saveAs(archive);
    await c1.close();
    await stop(first.child);
    const again=await start(db1);
    const cAgain=await browser.newContext({...opts,baseURL:again.url});
    await make_en(cAgain);
    const pageAgain=await cAgain.newPage();
    await pageAgain.goto(again.url);
    await assertVisibleOrder(pageAgain,['a','c','d','b']);
    await cAgain.close();

    const second=await start(db2);
    const c2=await browser.newContext({...opts,baseURL:second.url});
    await make_en(c2);
    const page2=await c2.newPage();
    page2.on('pageerror',e=>errors.push(String(e)));
    await page2.goto(second.url);
    await page2.locator('#workspace-transfer-trigger').click();
    await page2.locator('input[type=file]').setInputFiles(archive);
    await page2.getByRole('button',{name:'Replace workspace',exact:true}).click();
    await assertVisibleOrder(page2,['a','c','d','b']);
    assert.deepEqual((await W(page2)).projects,committed.projects);
    await page2.getByRole('dialog',{name:'Workspace transfer'}).getByRole('button',{name:'Close',exact:true}).click();
    for (const [lang,label] of [['ru','Переместить выше'],['uk','Перемістити вище']]) {
      await page2.locator('#goosedesk-language-trigger').click();
      await page2.locator('#goosedesk-language-'+lang).click();
      await page2.waitForFunction(l=>document.documentElement.lang===l&&document.activeElement?.id==='goosedesk-language-trigger',lang);
      await row(page2,'b').press('Shift+F10');
      await page2.getByRole('menuitem',{name:label,exact:true}).waitFor();
      await page2.keyboard.press('Escape');
      await expect(page2,'b');
      assert.deepEqual((await W(page2)).projects,committed.projects);
    }
    await c2.close();
    assert.deepEqual(errors,[]);
    console.log('PASS pointer insertion/cancel, no-op, keyboard/menu, focused/active selection, undo, stale conflict, restart and browser-profile transfer');
  } finally {await browser.close();}
})().catch(e=>{console.error(e);process.exitCode=1;}).finally(async()=>{
  await Promise.all(servers.map(stop));rmSync(temp,{recursive:true,force:true});
});

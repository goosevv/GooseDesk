// Real release WASM, HTTP revision fence, and a disposable SQLite workspace.
const assert = require('node:assert/strict');
const { spawn } = require('node:child_process');
const { once } = require('node:events');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { chromium } = require(process.env.GOOSEDESK_TEST_PLAYWRIGHT || 'playwright');

const root = path.resolve(__dirname, '../../..');
const scratch = fs.mkdtempSync(path.join(os.tmpdir(), 'goosedesk-card-relation-ui-'));
const exe = process.env.GOOSEDESK_TEST_EXE || path.join(root, 'target', 'debug',
  process.platform === 'win32' ? 'goosedesk-server.exe' : 'goosedesk-server');
const web = process.env.GOOSEDESK_TEST_WEB || path.join(root, 'crates', 'ui', 'dist');
const service = spawn(exe, [], {
  cwd: root, env: { ...process.env, GOOSEDESK_PORT:'0', GOOSEDESK_DB_PATH:path.join(scratch, 'relations.sqlite'),
    GOOSEDESK_WEB_DIR:web, GOOSEDESK_SEED_DEMO:'1' }, stdio:['ignore','pipe','inherit']
});
const started = new Promise((resolve,reject)=>{
  const timer = setTimeout(()=>reject(Error('server did not start')),7000);
  service.stdout.on('data', buf=>{
    const url=String(buf).match(/http:\/\/127\.0\.0\.1:\d+/)?.[0];
    if(url){clearTimeout(timer);resolve(url);}
  });
  service.once('error',e=>{clearTimeout(timer);reject(e);});
});

async function run() {
  const url = await started;
  const options = { headless: true };
  if (process.env.GOOSEDESK_TEST_CHROMIUM_HELPER) {
    const helper = (await import(process.env.GOOSEDESK_TEST_CHROMIUM_HELPER)).default;
    Object.assign(options,{executablePath:await helper.executablePath(),args:helper.args});
  } else if (process.env.GOOSEDESK_TEST_CHROMIUM) {
    Object.assign(options,{executablePath:process.env.GOOSEDESK_TEST_CHROMIUM,args:['--no-sandbox','--disable-dev-shm-usage']});
  }
  const browser = await chromium.launch(options);
  try {
    const page = await browser.newPage({viewport:{width:1320,height:850}});
    page.setDefaultTimeout(9000);
    const errors=[];
    page.on('pageerror',e=>errors.push(String(e)));
    await page.addInitScript(()=>localStorage.setItem('goosedesk.lang','en'));
    const W=async()=>page.request.get(url+'/api/workspace').then(r=>r.json());
    const project=()=>W().then(w=>w.projects.find(p=>p.id==='demo-launch'));
    const tree=()=>project().then(p=>p.trees[0]);
    const link=(source,target)=>({source_id:source,target_id:target});
    async function waitFor(predicate) {
      for(let i=0;i<40;i++){if(await predicate())return;await page.waitForTimeout(90);}
      throw Error('Workspace did not reach the expected persisted state');
    }
    const dialog=page.getByRole('dialog',{name:'Card links'});
    const row=id=>page.locator('#project-row-'+id);
    const card=id=>page.locator('#canvas-node-'+id);
    const open=async(id)=>{
      await card(id).click({button:'right'});
      await page.locator('#node-menu-relations').click();
      await dialog.waitFor();
    };
    const close=async()=>{
      // SQLite may already be updated while the UI waits for the response.
      await page.waitForFunction(()=>document.getElementById('relations-close')?.disabled===false);
      // Simulate the transient out-of-dialog focus after a live control update.
      await page.locator('.search-trigger').focus();
      await page.keyboard.press('Escape');
      await dialog.waitFor({state:'hidden'});
      await page.waitForFunction(()=>document.activeElement?.id==='canvas-node-demo-landing');
    };
    const add=async(id,count)=>{
      await page.locator('#relation-card-choice').selectOption(id);
      await page.locator('#relation-add-card').click();
      await waitFor(async()=>(await tree()).links?.length===count);
      await dialog.locator('.relation-list li').nth(count-1).waitFor();
    };
    await page.goto(url);
    await open('demo-landing');
    assert.equal(await page.locator('#relation-card-choice option[value=demo-launch-root]').count(),0,
      'A current parent cannot be picked again as an incoming supplemental link');
    let resumeSave, saving;
    const blocked=new Promise(resolve=>saving=resolve);
    const allow=new Promise(resolve=>resumeSave=resolve);
    const hold=async route=>{
      if(route.request().method()==='PUT'){saving();await allow;}
      await route.continue();
    };
    await page.route('**/api/workspace',hold);
    const first=add('demo-copy',1);
    await blocked;
    try{
      await page.locator('.search-trigger').focus();
      await page.keyboard.press('Escape');
      assert.equal(await dialog.isVisible(),true);
      assert.equal(await page.locator('#relations-close').isDisabled(),true);
    } finally {resumeSave();}
    await first;
    await page.unroute('**/api/workspace',hold);
    await add('demo-photos',2);
    assert.equal(await page.locator('#relation-card-choice option[value=demo-copy]').count(),0);
    await page.locator('#relation-direction').selectOption('out');
    assert.equal(await page.locator('#relation-card-choice option[value=demo-launch-root]').count(),1,
      'The reverse of a parent relationship is a valid supplemental link');
    await add('demo-copy',3); // loop of secondary links, not a parent cycle
    const parentId=(await tree()).nodes.find(n=>n.id==='demo-landing').parent_id;
    assert.equal(parentId,'demo-launch-root');
    assert.deepEqual((await tree()).links.map(({source_id,target_id})=>link(source_id,target_id)),[
      link('demo-copy','demo-landing'), link('demo-photos','demo-landing'), link('demo-landing','demo-copy')
    ]);
    assert.equal(new Set((await tree()).links.map(l=>l.id)).size,3);

    await page.locator('#relation-project-choice').selectOption('demo-book-club');
    await page.locator('#relation-link-project').click();
    await waitFor(async()=>(await tree()).nodes.find(n=>n.id==='demo-landing').linked_project_id==='demo-book-club');
    await page.locator('#relation-visit-project').waitFor();
    const exportResponse=await page.request.get(url+'/api/export?format=prompt&project_id=demo-launch&tree_id=demo-launch-plan&scope_node_id=demo-landing');
    assert.equal(exportResponse.status(),200);
    const prompt=await exportResponse.text();
    for(const str of ['demo-book-club','demo-photos','demo-copy','Клуб читателей',...(await tree()).links.map(l=>l.id)])
      assert.ok(!prompt.includes(str),str);

    await close();
    await page.locator('#card-open-linked-project').waitFor();
    assert.equal(await row('demo-launch').getAttribute('aria-current'),'page');
    await card('demo-landing').click();
    assert.equal(await row('demo-launch').getAttribute('aria-current'),'page');
    await page.locator('#card-open-linked-project').click();
    await page.waitForFunction(()=>document.getElementById('project-row-demo-book-club').getAttribute('aria-current')==='page');
    await row('demo-launch').click();
    await card('demo-landing').click();

    // A plain restart/refresh preserves the shortcut; removal never deletes
    // another project and can be undone from GooseDesk's normal Undo control.
    await page.reload();
    await page.locator('#card-open-linked-project').waitFor();
    await open('demo-landing');
    await page.locator('#relation-unlink-project').click();
    await waitFor(async()=>!(await tree()).nodes.find(n=>n.id==='demo-landing').linked_project_id);
    await close();
    await page.getByRole('button',{name:'Undo',exact:true}).click();
    await page.locator('#card-open-linked-project').waitFor();
    await row('demo-book-club').click({button:'right'});
    await page.locator('#project-menu-1').click();
    await page.getByRole('dialog',{name:'Delete project'}).getByRole('button',{name:'Delete',exact:true}).click();
    await page.locator('.card-project-missing').waitFor();
    assert.equal((await tree()).nodes.find(n=>n.id==='demo-landing').linked_project_id,'demo-book-club');
    await page.getByRole('button',{name:'Undo',exact:true}).click();
    await page.locator('#card-open-linked-project').waitFor();

    // Edit and drag promote only the duplicate forward relationship, and Undo
    // restores its ID while leaving reverse and unrelated links intact.
    const edgesBeforePromotion=(await tree()).links;
    const parent=async()=> (await tree()).nodes.find(n=>n.id==='demo-landing').parent_id;
    const undo=page.getByRole('button',{name:'Undo',exact:true});
    const expectPromotion=async()=>{
      await waitFor(async()=>await parent()==='demo-copy');
      assert.deepEqual((await tree()).links,edgesBeforePromotion.filter(l=>!(l.source_id==='demo-copy'&&l.target_id==='demo-landing')));
      await undo.click();
      await waitFor(async()=>await parent()==='demo-launch-root');
      assert.deepEqual((await tree()).links,edgesBeforePromotion);
    };
    await card('demo-landing').click();
    await page.locator('#inspector-edit').click();
    const editDialog=page.getByRole('dialog');
    await editDialog.locator('select[name=parent]').selectOption('demo-copy');
    await editDialog.locator('button[type=submit]').click();
    await editDialog.waitFor({state:'hidden'});
    await expectPromotion();

    const handle=page.locator('[data-parent-source=demo-landing]');
    await handle.waitFor();
    await page.waitForFunction(()=>document.querySelector('[data-parent-source=demo-landing]')?.disabled===false);
    const handleBox=await handle.boundingBox(), targetBox=await card('demo-copy').boundingBox();
    assert.ok(handleBox && targetBox,'Visible drag start and target');
    await page.mouse.move(handleBox.x+handleBox.width/2,handleBox.y+handleBox.height/2);
    await page.mouse.down();
    await page.mouse.move(targetBox.x+targetBox.width/2,targetBox.y+targetBox.height/2,{steps:8});
    await page.locator('#canvas-node-demo-copy.parent-link-target').waitFor();
    await page.mouse.up();
    await expectPromotion();

    await open('demo-launch-root');
    await page.locator('#relation-direction').selectOption('out');
    assert.equal(await page.locator('#relation-card-choice option[value=demo-landing]').count(),0,
      'An existing child is excluded in the outgoing direction');
    await page.waitForFunction(()=>document.getElementById('relations-close')?.disabled===false);
    await page.locator('#relations-close').click();
    await dialog.waitFor({state:'hidden'});

    // Deleting a linked card cleans both ends of its directed relationships;
    // restoring the workspace restores the original IDs rather than new ones.
    const expected=(await tree()).links.map(l=>l.id);
    await card('demo-copy').click({button:'right'});
    await page.locator('#canvas-menu-2').click();
    await page.getByRole('dialog').getByRole('button',{name:'Delete',exact:true}).click();
    await card('demo-copy').waitFor({state:'hidden'});
    assert.deepEqual((await tree()).links.map(({source_id,target_id})=>link(source_id,target_id)),[link('demo-photos','demo-landing')]);
    await page.getByRole('button',{name:'Undo',exact:true}).click();
    await card('demo-copy').waitFor();
    assert.deepEqual((await tree()).links.map(l=>l.id),expected);
    assert.deepEqual(errors,[]);
    console.log('PASS: distinct relationships, Edit/drag parent promotion, project shortcut, privacy, persistence and Undo');
  } finally {
    await browser.close();
  }
}
run().catch(e=>{console.error(e);process.exitCode=1;}).finally(async()=>{
  if(service.exitCode===null && service.signalCode===null){
    const stopped=once(service,'exit'); service.kill(); await stopped;
  }
  fs.rmSync(scratch,{recursive:true,force:true});
});

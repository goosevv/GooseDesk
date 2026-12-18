// Real release WASM + local Rust API, seeded only with a disposable graph.
const assert=require('node:assert/strict');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {mkdtempSync,rmSync}=require('node:fs');
const {tmpdir}=require('node:os');
const {join,resolve}=require('node:path');
const {chromium}=require(process.env.GOOSEDESK_TEST_PLAYWRIGHT||'playwright');
const root=resolve(__dirname,'../../..');
const dir=mkdtempSync(join(tmpdir(),'goosedesk-graph-status-'));
const bin=process.env.GOOSEDESK_TEST_EXE||join(root,'target/debug',process.platform==='win32'?'goosedesk-server.exe':'goosedesk-server');
const web=process.env.GOOSEDESK_TEST_WEB||join(root,'crates/ui/dist');
const server=spawn(bin,[],{cwd:root,env:{...process.env,GOOSEDESK_PORT:'0',GOOSEDESK_DB_PATH:join(dir,'graph.sqlite'),GOOSEDESK_WEB_DIR:web,
  GOOSEDESK_SEED_DEMO:'0'},stdio:['ignore','pipe','inherit']});
const node=(id,parent_id,title,status='todo')=>({id,parent_id,title,kind:'task',status,notes:'',next_step:'',comments:[]});
const links=[
  {id:'planned-arrow',source_id:'doing',target_id:'todo'},
  {id:'frozen-arrow',source_id:'todo',target_id:'frozen'},
];
const seeded={revision:0,projects:[{id:'p',title:'Synthetic project',trees:[{id:'t',title:'Synthetic tree',nodes:[
  node('root',null,'Clicked parent','done'),
  node('todo','root','Planned'),
  node('doing','root','In progress','doing'),
  node('frozen','root','Frozen','frozen'),
  node('done','root','Finished','done'),
],links}]}]};
const texts={
  ru:['Действия с узлом','Создать подзадачу','Название','Добавить','Увеличить','Список','Статус','В работе'],
  uk:['Дії з вузлом','Створити підзавдання','Назва','Додати','Збільшити','Список','Статус','У роботі'],
  en:['Node actions','Create subtask','Title','Add','Zoom in','List','Status','In progress'],
};
let browser;
(async()=>{
  let timer;
  let line;
  try{
    line=String((await Promise.race([once(server.stdout,'data'),new Promise((_,reject)=>{
      timer=setTimeout(()=>reject(Error('Local test server did not start')),8000);
      server.once('exit',code=>reject(Error('Local test server stopped: '+code)));
    })]))[0]);
  }finally{clearTimeout(timer);}
  const url=line.match(/http:\/\/127\.0\.0\.1:\d+/)?.[0];
  assert.ok(url,line);
  const ws=()=>fetch(url+'/api/workspace').then(r=>r.json());
  const seed=await fetch(url+'/api/workspace',{method:'PUT',headers:{'Content-Type':'application/json'},body:JSON.stringify(seeded)});
  assert.ok(seed.ok,await seed.text());
  let launch={headless:true};
  if(process.env.GOOSEDESK_TEST_CHROMIUM)launch={...launch,executablePath:process.env.GOOSEDESK_TEST_CHROMIUM,args:['--no-sandbox','--disable-dev-shm-usage']};
  browser=await chromium.launch(launch);
  for(const [lang, l] of Object.entries(texts)){
    const [menuText,createText,titleText,submitText,zoomText,listText]=l;
    const reduced=lang==='uk';
    const page=await browser.newPage({viewport:{width:1320,height:900},reducedMotion:reduced?'reduce':'no-preference'});
    page.setDefaultTimeout(6500);
    const errors=[];page.on('pageerror',e=>errors.push(e.message));
    await page.addInitScript(lang=>{
      localStorage.setItem('goosedesk.lang',lang);
      localStorage.setItem('goosedesk.theme',lang==='ru'?'light':'dark');
    },lang);
    await page.goto(url);
    await page.locator('.map-grid.canvas-ready').waitFor();
    const rootCard=page.locator('#canvas-node-root');
    const edge=(type,target)=>page.locator('.connection[data-edge-type="'+type+'"][data-edge-target="'+target+'"]');
    const style=el=>el.evaluate(e=>{
      const r=getComputedStyle(e);
      return {stroke:r.stroke,dash:r.strokeDasharray,motion:r.animationName,iterations:r.animationIterationCount,width:r.strokeWidth};
    });
    const categories=['todo','doing','done','frozen'];
    const palette=await Promise.all(categories.map(async id=>{
      const p=edge('parent',id);
      assert.equal(await p.getAttribute('data-edge-status'),id);
      assert.equal(await p.getAttribute('data-edge-source'),'root');
      return style(p);
    }));
    assert.equal(new Set(palette.map(p=>p.stroke)).size,4);
    assert.notEqual(palette[0].dash,'none');
    assert.equal(palette[0].motion,reduced?'none':'goosedesk-planned-edge');
    for(const p of palette.slice(1)){
      assert.equal(p.motion,'none');
      assert.equal(p.dash,'none');
    }
    const planLink=edge('supplementary','todo');
    const blueLink=edge('supplementary','frozen');
    assert.equal(await planLink.getAttribute('marker-end'),'url(#goosedesk-supplementary-arrow)');
    assert.equal(await planLink.getAttribute('data-edge-source'),'doing');
    const [ps,fs]=await Promise.all([style(planLink),style(blueLink)]);
    assert.equal(ps.stroke,palette[0].stroke);
    assert.equal(fs.stroke,palette[3].stroke);
    assert.notEqual(ps.dash,palette[0].dash);
    assert.notEqual(fs.dash,'none');
    assert.equal(ps.motion,reduced?'none':'goosedesk-planned-supplementary-edge');
    assert.equal(fs.motion,'none');
    await page.locator('#canvas-node-frozen').click();
    const selectedBlue=await style(edge('parent','frozen'));
    assert.equal(selectedBlue.stroke,palette[3].stroke,'selection must not hide the target status');
    assert.ok(Number.parseFloat(selectedBlue.width)>Number.parseFloat(palette[3].width));
    await page.getByRole('button',{name:zoomText,exact:true}).click();
    await page.locator('.zoom-number').getByText('110%',{exact:true}).waitFor();
    assert.equal((await style(planLink)).stroke,ps.stroke);
    assert.equal(await planLink.count(),1);

    const before=await ws();
    const menu=page.getByRole('menu',{name:menuText,exact:true});
    const modal=page.getByRole('dialog',{name:createText,exact:true});
    const title=modal.getByRole('textbox',{name:titleText,exact:true});
    const focus=id=>page.waitForFunction(arg=>document.activeElement?.id===arg,id);
    const openCreate=async card=>{
      await card.press('Shift+F10');
      await menu.waitFor();
      const option=menu.getByRole('menuitem',{name:createText,exact:true});
      await option.press('Enter');
      await modal.waitFor();
      await page.waitForFunction(()=>document.activeElement===document.querySelector('.quick-child-dialog input[name=title]'));
      assert.match(await modal.locator('.quick-child-parent').textContent(),/Clicked parent/);
    };
    // Test folding only before adding an extra child, so all persisted links are still known.
    await page.locator('#fold-root').click();
    await edge('parent','todo').waitFor({state:'detached'});
    await planLink.waitFor({state:'detached'});
    await blueLink.waitFor({state:'detached'});
    await openCreate(rootCard);
    await title.fill('This draft is canceled');
    await page.keyboard.press('Escape');
    await modal.waitFor({state:'hidden'});
    await focus('canvas-node-root');
    assert.equal(await planLink.count(),0,'cancel leaves branch folded');
    assert.deepEqual(await ws(),before);

    if(lang==='ru'){
      await openCreate(rootCard);
      await title.fill('Child via context menu');
      await modal.getByRole('button',{name:submitText,exact:true}).click();
      await modal.waitFor({state:'hidden'});
      const result=await ws();
      const tree=result.projects[0].trees[0];
      assert.equal(result.revision,before.revision+1);
      const created=tree.nodes.find(v=>v.title==='Child via context menu');
      assert.equal(created.parent_id,'root');
      assert.equal(created.status,'todo');
      assert.equal(created.kind,'task');
      assert.deepEqual(tree.links,links);
      await edge('parent',created.id).waitFor();
      await planLink.waitFor();
      await focus('canvas-node-'+created.id);
      assert.equal(await page.locator('#canvas-node-'+created.id).getAttribute('class').then(v=>v.includes('selected')),true);
      // Deleting one link endpoint cleans the supplementary references in the
      // same atomic mutation and leaves unrelated links intact.
      await page.locator('#canvas-node-frozen').press('Shift+F10');
      await menu.getByRole('menuitem',{name:'Удалить ветку',exact:true}).click();
      const confirm=page.getByRole('dialog',{name:'Удалить ветку',exact:true});
      await confirm.getByRole('button',{name:'Удалить',exact:true}).click();
      await confirm.waitFor({state:'hidden'});
      const deleted=await ws();
      assert.deepEqual(deleted.projects[0].trees[0].links,[links[0]]);
      await page.getByRole('button',{name:'Отменить действие',exact:true}).click();
      await blueLink.waitFor();
      assert.deepEqual((await ws()).projects[0].trees[0].links,links);
    }
    if(lang==='en'){
      await page.getByRole('button',{name:listText,exact:true}).click();
      await openCreate(page.locator('#list-node-root'));
      await title.fill('Child created while in list');
      await modal.getByRole('button',{name:submitText,exact:true}).click();
      await modal.waitFor({state:'hidden'});
      const row=(await ws()).projects[0].trees[0].nodes.find(v=>v.title==='Child created while in list');
      assert.equal(row.parent_id,'root');
      await focus('list-node-'+row.id);
      assert.equal(await page.locator('.map-grid').count(),0);
    }
    assert.deepEqual(errors,[]);
    await page.close();
  }
  console.log('PASS: 4 statuses, parent/supplementary distinction, reduced motion, zoom, selection, fold, RU/UK/EN subtask context and Escape, create/cancel/focus, list retained, prune and undo linked endpoint.');
})().catch(e=>{console.error(e);process.exitCode=1;}).finally(async()=>{
  if(browser)await browser.close();
  if(server.exitCode===null&&server.signalCode===null){const end=once(server,'exit');server.kill();await end;}
  rmSync(dir,{recursive:true,force:true});
});

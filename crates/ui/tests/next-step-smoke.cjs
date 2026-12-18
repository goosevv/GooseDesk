// Run against the real release UI and a local Rust server with disposable data.
const assert=require('node:assert/strict');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {mkdtempSync,rmSync}=require('node:fs');
const {tmpdir}=require('node:os');
const {join,resolve}=require('node:path');
const {chromium}=require(process.env.GOOSEDESK_TEST_PLAYWRIGHT||'playwright');
const root=resolve(__dirname,'../../..');
const dir=mkdtempSync(join(tmpdir(),'goosedesk-next-step-'));
const server=spawn(process.env.GOOSEDESK_TEST_EXE||join(root,'target/debug',process.platform==='win32'?'goosedesk-server.exe':'goosedesk-server'),[],{
  cwd:root,env:{...process.env,GOOSEDESK_PORT:'0',GOOSEDESK_SEED_DEMO:'0',GOOSEDESK_DB_PATH:join(dir,'next.sqlite'),
    GOOSEDESK_WEB_DIR:process.env.GOOSEDESK_TEST_WEB||join(root,'crates/ui/dist')},stdio:['ignore','pipe','inherit'],
});
const manual='Legacy manual step; do not discard';
const node=(id,parent_id,title,status,extra={})=>({id,parent_id,title,kind:'task',status,notes:'',next_step:'',...extra});
const link=(id,source_id,target_id)=>({id,source_id,target_id});
const fixture={revision:0,projects:[{id:'p',title:'Current project',trees:[{id:'t',title:'Main synthetic map',nodes:[
  node('source',null,'Starting point','doing',{next_step:manual,linked_project_id:'foreign'}),
  node('complete','source','Skip completed child','done'),
  node('ice','source','Skip frozen child','frozen'),
  node('alpha','source','First actionable child','todo'),
  node('beta','source','Second actionable child','doing'),
  node('incoming',null,'Ignore an incoming card','todo'),
  node('elsewhere',null,'Expandable branch','todo'),
  node('other-ice','elsewhere','Frozen cross-link','frozen'),
  node('target2','elsewhere','Second outgoing card','todo'),
  node('target1','elsewhere','First outgoing card','doing'),
  node('other-done','elsewhere','Completed cross-link','done'),
  node('keep-fold',null,'Leave this folded','todo'),
  node('keep-child','keep-fold','Keep this hidden','todo'),
],links:[link('in','incoming','source'),link('ice-link','source','other-ice'),link('done-link','source','other-done'),
  link('first-link','source','target1'),link('second-link','source','target2')]}]},
  {id:'foreign',title:'Elsewhere project',trees:[{id:'foreign-tree',title:'Private tree',nodes:[
    node('external-node',null,'Do not suggest another project','todo'),
  ]}]},
]};
const labels={
  en:['Next step','No open linked cards','Step note','List','Project map'],
  uk:['Наступний крок','Немає відкритих пов’язаних карток','Нотатка до кроку','Список','Карта проєкту'],
  ru:['Следующий шаг','Нет открытых связанных карточек','Заметка к шагу','Список','Карта проекта'],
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
  const put=async data=>{
    const r=await fetch(url+'/api/workspace',{method:'PUT',headers:{'Content-Type':'application/json'},body:JSON.stringify(data)});
    assert.equal(r.status,200,await r.text());
  };
  assert.deepEqual((await ws()).projects,[]);
  await put(fixture);
  browser=await chromium.launch({headless:true,...(process.env.GOOSEDESK_TEST_CHROMIUM?{executablePath:process.env.GOOSEDESK_TEST_CHROMIUM,args:['--no-sandbox','--disable-dev-shm-usage']}:{})});
  for(const [lang,[next,empty,note,list,map]] of Object.entries(labels)){
    const page=await browser.newPage({viewport:{width:1120,height:790},reducedMotion:'reduce'});
    page.setDefaultTimeout(6500);
    const errors=[];page.on('pageerror',e=>errors.push(e.message));
    await page.addInitScript(l=>{
      localStorage.setItem('goosedesk.lang',l);
      localStorage.setItem('goosedesk.theme',l==='ru'?'light':'dark');
    },lang);
    const card=id=>page.locator('#canvas-node-'+id);
    const listCard=id=>page.locator('#list-node-'+id);
    const inspector=page.locator('.inspector');
    const step=inspector.locator('.next-card-link');
    const button=(name,owner=page)=>owner.getByRole('button',{name,exact:true});
    const current=title=>inspector.getByRole('heading',{name:title,exact:true}).waitFor();
    const suggest=title=>button(title,inspector).waitFor();
    const focus=id=>page.waitForFunction(v=>document.activeElement?.id===v,id);
    const visibleInMap=id=>page.waitForFunction(v=>{
      const e=document.getElementById('canvas-node-'+v);
      const grid=document.querySelector('.map-grid.canvas-ready');
      if(!e||!grid)return false;
      const r=e.getBoundingClientRect(),g=grid.getBoundingClientRect();
      return r.right>g.left&&r.left<g.right&&r.bottom>g.top&&r.top<g.bottom;
    },id);
    await page.goto(url);
    await page.locator('.map-grid.canvas-ready').waitFor();
    const before=await ws();
    await card('source').click();
    await current('Starting point');
    await inspector.getByText(next,{exact:true}).waitFor();
    await suggest('First actionable child');
    assert.equal(await inspector.getByText(manual,{exact:true}).count(),0,'manual text is not the suggested card');

    await page.locator('#fold-source').click();
    await card('alpha').waitFor({state:'detached'});
    await focus('fold-source');
    await step.press('Enter');
    await current('First actionable child');
    await focus('canvas-node-alpha');
    await visibleInMap('alpha');
    await inspector.getByText(empty,{exact:true}).waitFor();
    assert.equal(await inspector.getByText(note,{exact:true}).count(),0,'no empty note label');

    await button(list).click();
    await listCard('source').click();
    await suggest('First actionable child');
    await step.click();
    await current('First actionable child');
    await focus('list-node-alpha');
    assert.equal(await page.locator('.map-grid').count(),0,'list stays list');
    assert.deepEqual(await ws(),before,'navigating makes no workspace writes');
    await button(map).click();

    if(lang==='ru'){
      const setStatus=async(id,status)=>{
        await card(id).click({button:'right'});
        const menu=page.getByRole('menu',{name:'Действия с узлом',exact:true});
        await menu.locator('#node-menu-status-trigger').click();
        await menu.locator('#node-menu-status-'+status).click();
        await card(id).locator('small[data-status='+status+']').waitFor();
        await card('source').click();
      };
      await setStatus('alpha','done');
      await suggest('Second actionable child');
      await setStatus('beta','frozen');
      await suggest('First outgoing card');
      await page.locator('#fold-keep-fold').click();
      await page.locator('#fold-elsewhere').click();
      await card('target1').waitFor({state:'detached'});
      await focus('fold-elsewhere');
      await step.press('Space');
      await current('First outgoing card');
      await focus('canvas-node-target1');
      await visibleInMap('target1');
      assert.equal(await card('keep-child').count(),0,'unrelated folds stay closed');

      await setStatus('target1','frozen');
      await suggest('Second outgoing card');
      await setStatus('target2','done');
      await inspector.getByText(empty,{exact:true}).waitFor();
      await inspector.getByText(note,{exact:true}).waitFor();
      await inspector.getByText(manual,{exact:true}).waitFor();
      assert.equal(await step.count(),0,'incoming links, completed links and other projects are not next cards');
      await inspector.locator('#inspector-edit').click();
      const edit=page.getByRole('dialog');
      assert.equal(await edit.getByLabel(note,{exact:true}).inputValue(),manual);
      await page.waitForFunction(()=>document.activeElement?.matches('.modal input[name=title]'));
      await page.keyboard.press('Escape');
      await edit.waitFor({state:'hidden'});
      await page.reload();
      await current('Starting point');
      await inspector.getByText(manual,{exact:true}).waitFor();
      const saved=await ws();
      assert.equal(saved.projects[0].trees[0].nodes.find(n=>n.id==='source').next_step,manual);
      assert.equal(saved.revision,before.revision+4,'four deliberate status changes only');

      await button('Для ИИ').click();
      await page.getByRole('combobox',{name:'Область экспорта и правок',exact:true}).selectOption('branch');
      await button('Вставить правки').click();
      await page.locator('textarea.patch-input').fill(JSON.stringify({base_revision:saved.revision,project_id:'p',tree_id:'t',
        operations:[{op:'update',id:'alpha',status:'doing'}]}));
      await button('Предпросмотр').click();
      const banner=page.locator('.preview-banner');
      await banner.waitFor();
      await suggest('First actionable child');
      await step.click();
      await current('First actionable child');
      await focus('canvas-node-alpha');
      assert.equal(await banner.count(),1,'visiting a card does not dismiss the pinned preview');
      assert.equal(await page.locator('#ai-scope-title').textContent(),'Starting point');
      assert.deepEqual(await ws(),saved,'navigating preview does not save it');
      await button('Отмена',banner).click();
      await banner.waitFor({state:'hidden'});
    }
    assert.deepEqual(errors,[]);
    await page.close();
  }
  console.log('PASS: next card in RU/UK/EN; ordered open children and outgoing links; status changes, folding and focus, list; manual note preserved; preview scope intact; navigation read-only.');
})().catch(e=>{console.error(e);process.exitCode=1;}).finally(async()=>{
  if(browser)await browser.close();
  if(server.exitCode===null&&server.signalCode===null){const end=once(server,'exit');server.kill();await end;}
  rmSync(dir,{recursive:true,force:true});
});

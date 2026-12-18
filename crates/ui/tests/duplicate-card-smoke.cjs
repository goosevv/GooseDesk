// Real local GooseDesk API + optimized WASM, confined to disposable fixtures.
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {tmpdir}=require('node:os');
const {resolve,join}=require('node:path');
const {chromium}=require(process.env.GOOSEDESK_TEST_PLAYWRIGHT||'playwright');
const root=resolve(__dirname,'../../..');
const temp=fs.mkdtempSync(join(tmpdir(),'goosedesk-card-actions-'));
const exe=process.env.GOOSEDESK_TEST_EXE||join(root,'target/debug',process.platform==='win32'?'goosedesk-server.exe':'goosedesk-server');
const web=process.env.GOOSEDESK_TEST_WEB||join(root,'crates/ui/dist');
const service=spawn(exe,[],{cwd:root,env:{...process.env,GOOSEDESK_PORT:'0',GOOSEDESK_SEED_DEMO:'0',
  GOOSEDESK_WEB_DIR:web,GOOSEDESK_DB_PATH:join(temp,'workspace.sqlite')},stdio:['ignore','pipe','inherit']});
const fullTitle='Ще одна важлива тестова картка із довгою назвою, яка обрізається у карті але не в збережених даних.';
const node=(id,parent_id,title,fields={})=>({id,parent_id,title,kind:'task',status:'todo',notes:'',next_step:'',...fields});
const sourceRow=node('source','root',fullTitle,{status:'frozen',notes:'Synthetic notes',next_step:'Synthetic next step',comments:[{id:'local',text:'Never copy this comment'}]});
const fixture={revision:0,projects:[{id:'p',title:'Synthetic project',trees:[{id:'t',title:'Synthetic tree',nodes:[
  node('blocker',null,'Existing moved blocker'),node('root',null,'Parent'),sourceRow,
  node('desc','source','Child remains under original'),node('next','root','Following sibling'),
]}]}]};
const phrases={
  ru:['Действия с узлом','Дублировать карточку','Выбор статуса','Заморожено'],
  uk:['Дії з вузлом','Дублювати картку','Вибір статусу','Заморожено'],
  en:['Node actions','Duplicate card','Choose status','Frozen'],
};
const store=(id)=>'goosedesk.canvas.1:t:'+id;
const overlap=(a,b)=>a.x<b.x+b.width&&b.x<a.x+a.width&&a.y<b.y+b.height&&b.y<a.y+a.height;
let browser;
(async()=>{
  let timer;
  let line;
  try{
    line=String((await Promise.race([once(service.stdout,'data'),new Promise((_,reject)=>{
      timer=setTimeout(()=>reject(Error('Local test server did not start')),8000);
      service.once('exit',code=>reject(Error('Local test server stopped: '+code)));
    })]))[0]);
  }finally{clearTimeout(timer);}
  const url=line.match(/http:\/\/127\.0\.0\.1:\d+/)?.[0];
  assert.ok(url,line);
  const ws=()=>fetch(url+'/api/workspace').then(r=>r.json());
  const seed=await fetch(url+'/api/workspace',{method:'PUT',headers:{'Content-Type':'application/json'},body:JSON.stringify(fixture)});
  assert.ok(seed.ok,await seed.text());
  let launch={headless:true};
  if(process.env.GOOSEDESK_TEST_CHROMIUM)launch={...launch,executablePath:process.env.GOOSEDESK_TEST_CHROMIUM,args:['--no-sandbox','--disable-dev-shm-usage']};
  browser=await chromium.launch(launch);
  for(const [lang, labels] of Object.entries(phrases)){
    const [menuText,duplicateText,statusText,frozen]=labels;
    const page=await browser.newPage({viewport:{width:810,height:580},reducedMotion:'reduce'});
    const errors=[];page.on('pageerror',e=>errors.push(e.message));
    page.setDefaultTimeout(6500);
    await page.addInitScript(({lang, a,b})=>{
      localStorage.setItem('goosedesk.lang',lang);
      localStorage.setItem('goosedesk.theme',lang==='ru'?'light':'dark');
      localStorage.setItem(a,'325,200'); // source: x667 y377
      localStorage.setItem(b,'607,444'); // blocker: x667 y499, preferred duplicate spot
    },{lang,a:store('source'),b:store('blocker')});
    await page.goto(url);
    await page.locator('.map-grid.canvas-ready').waitFor();
    const canvas=id=>page.locator('#canvas-node-'+id);
    const source=canvas('source');
    const trigger=page.locator('#node-menu-status-trigger');
    const menu=page.getByRole('menu',{name:menuText,exact:true});
    const choices=page.getByRole('menu',{name:statusText,exact:true});
    const duplicate=menu.getByRole('menuitem',{name:duplicateText,exact:true});
    const focus=id=>page.waitForFunction(id=>document.activeElement?.id===id,id);
    const edge=async()=>{
      // Simulate right-click at the bottom-right edge, independently of card coordinates.
      await source.evaluate(el=>el.dispatchEvent(new MouseEvent('contextmenu',
        {button:2,clientX:804,clientY:574,bubbles:true,cancelable:true})));
      await menu.waitFor();
      await focus('node-menu-status-trigger');
      const rect=await menu.boundingBox();
      assert.ok(rect.x>=550&&rect.x+rect.width<=810&&rect.y>=0&&rect.y+rect.height<=580,JSON.stringify(rect));
    };
    const before=await ws();
    await edge();
    assert.equal(await trigger.getAttribute('aria-expanded'),'false');
    assert.equal(await choices.isVisible(),false);
    assert.equal(await trigger.locator('[data-status=frozen]').textContent(),frozen);
    await trigger.hover(); // mere hover must not unexpectedly pop a new menu
    assert.equal(await trigger.getAttribute('aria-expanded'),'false');
    await page.keyboard.press('ArrowRight');
    await choices.waitFor();
    await focus('node-menu-status-frozen');
    const rect=await choices.boundingBox();
    assert.ok(rect.x>=0&&rect.x+rect.width<=810&&rect.y>=0&&rect.y+rect.height<=580,JSON.stringify(rect));
    const current=choices.getByRole('menuitemradio',{name:frozen,checked:true});
    assert.equal(await current.count(),1);
    assert.equal(await trigger.getAttribute('aria-expanded'),'true');
    await page.keyboard.press('Home');
    await focus('node-menu-status-todo');
    await page.keyboard.press('End');
    await focus('node-menu-status-frozen');
    await page.keyboard.press('Escape');
    await choices.waitFor({state:'hidden'});
    await focus('node-menu-status-trigger');
    assert.equal(await menu.isVisible(),true);
    await trigger.click();
    await choices.waitFor();
    // A click in the surrounding chrome may be above the map's own overlay.
    // Check both this case and a click on the regular outside layer.
    for (const [x,y] of [[30,50],[300,90]]) {
      const outside=await page.evaluate(([x,y])=>{
        const hit=document.elementFromPoint(x,y);
        const r=document.querySelector('.node-context-menu')?.getBoundingClientRect();
        return {x,y,rect:r?.toJSON(),found:hit?.outerHTML?.slice(0,180),inMenu:!!hit?.closest('.canvas-menu')};
      },[x,y]);
      assert.equal(outside.inMenu,false,JSON.stringify(outside));
      await page.mouse.click(x,y);
      await menu.waitFor({state:'hidden'}).catch(e=>{throw Error(JSON.stringify(outside),{cause:e});});
      await focus('canvas-node-source');
      if(x===30){await edge();await trigger.click();await choices.waitFor();}
    }
    assert.deepEqual(await ws(),before);
    assert.deepEqual(await page.evaluate(({a,b})=>[localStorage.getItem(a),localStorage.getItem(b)],
      {a:store('source'),b:store('blocker')}),['325,200','607,444']);

    if(lang==='ru'){
      await source.press('Shift+F10');
      await focus('node-menu-status-trigger');
      await duplicate.focus();
      await page.keyboard.press('Enter');
      await menu.waitFor({state:'hidden'});
      await page.waitForFunction(()=>document.querySelector('.node.selected')?.id!=='canvas-node-source'&&
        document.querySelector('.node.selected')?.id?.startsWith('canvas-node-n-'));
      const after=await ws();
      assert.equal(after.revision,before.revision+1);
      const original=before.projects[0].trees[0].nodes;
      const nodes=after.projects[0].trees[0].nodes;
      const copy=nodes[3];
      const {comments,...editable}=sourceRow;
      assert.deepEqual(copy,{...editable,id:copy.id});
      assert.ok(copy.id&&copy.id!=='source');
      assert.deepEqual(nodes.filter(n=>n.id!==copy.id),original);
      assert.deepEqual(nodes.filter(n=>n.parent_id==='root').map(n=>n.id),['source',copy.id,'next']);
      assert.equal(nodes.filter(n=>n.parent_id===copy.id).length,0);
      const selected=canvas(copy.id);
      await focus('canvas-node-'+copy.id);
      assert.equal(await selected.getAttribute('title'),fullTitle);
      const pos=await selected.boundingBox();
      assert.ok(pos);
      for(const id of ['blocker','source','desc','next','root']){
        assert.ok(!overlap(pos,await canvas(id).boundingBox()),'duplicate overlaps '+id);
      }
      const offset=await page.evaluate(k=>localStorage.getItem(k),store(copy.id));
      assert.ok(/^(-?\d+),(-?\d+)$/.test(offset),'nondefault collision-safe placement must persist locally');
      await page.reload();
      await canvas(copy.id).waitFor();
      assert.equal(await page.evaluate(k=>localStorage.getItem(k),store(copy.id)),offset);
      assert.deepEqual(await ws(),after);
      await page.getByRole('button',{name:'Отменить действие',exact:true}).click();
      await selected.waitFor({state:'detached'});
      const undone=await ws();
      assert.equal(undone.revision,after.revision+1);
      assert.deepEqual(undone.projects,before.projects);
    }
    assert.deepEqual(errors,[]);
    await page.close();
  }
  console.log('PASS: localized two-level status UI, both themes, bottom-right fit, pointer/keyboard and outside dismissal without writes; exact isolated clone, sibling ordering, collision-safe placement, reload and undo.');
})().catch(e=>{console.error(e);process.exitCode=1;}).finally(async()=>{
  if(browser)await browser.close();
  if(service.exitCode===null&&service.signalCode===null){const exited=once(service,'exit');service.kill();await exited;}
  fs.rmSync(temp,{recursive:true,force:true});
});

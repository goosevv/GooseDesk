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
  {id:'active-arrow',source_id:'done',target_id:'doing'},
  {id:'done-arrow',source_id:'doing',target_id:'done'},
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
    const expected=lang==='ru'?{
      todo:'rgb(137, 105, 0)',doing:'rgb(40, 115, 70)',done:'rgb(40, 115, 70)',frozen:'rgb(58, 104, 165)',
    }:{
      todo:'rgb(231, 186, 84)',doing:'rgb(117, 212, 147)',done:'rgb(117, 212, 147)',frozen:'rgb(141, 184, 246)',
    };
    const palette={};
    for(const type of ['parent','supplementary']){
      for(const [status,stroke] of Object.entries(expected)){
        const link=edge(type,status);
        const source=type==='parent'?'root':links.find(l=>l.target_id===status).source_id;
        assert.equal(await link.getAttribute('data-edge-status'),status);
        assert.equal(await link.getAttribute('data-edge-source'),source);
        assert.equal(await link.getAttribute('marker-end'),type==='supplementary'?'url(#goosedesk-supplementary-arrow)':null);
        const dashed=['todo','doing'].includes(status);
        const moving=dashed&&!reduced;
        const current=await style(link);
        if(type==='parent')palette[status]=current;
        assert.equal(current.stroke,stroke,`${lang} ${type} ${status}: color`);
        assert.equal(current.dash,dashed?'4px, 6px':'none',`${lang} ${type} ${status}: line style`);
        assert.equal(current.motion,moving?'goosedesk-moving-edge':'none',`${lang} ${type} ${status}: animation`);
        if(moving){
          assert.equal(current.iterations,'infinite');
          const advances=await link.evaluate(async e=>{
            const offset=getComputedStyle(e).strokeDashoffset;
            for(let i=0;i<8;i++){
              await new Promise(requestAnimationFrame);
              if(getComputedStyle(e).strokeDashoffset!==offset)return true;
            }
            return false;
          });
          assert.equal(advances,true,`${lang} ${type} ${status}: actual dash movement`);
        }
      }
    }
    const planLink=edge('supplementary','todo');
    const blueLink=edge('supplementary','frozen');
    await page.locator('#canvas-node-frozen').click();
    const selectedBlue=await style(edge('parent','frozen'));
    assert.equal(selectedBlue.stroke,palette.frozen.stroke,'selection must not hide the target status');
    assert.ok(Number.parseFloat(selectedBlue.width)>Number.parseFloat(palette.frozen.width));
    await page.getByRole('button',{name:zoomText,exact:true}).click();
    await page.locator('.zoom-number').getByText('110%',{exact:true}).waitFor();
    assert.equal((await style(planLink)).stroke,palette.todo.stroke);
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
      assert.deepEqual(deleted.projects[0].trees[0].links,links.filter(l=>l.target_id!=='frozen'));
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
  console.log('PASS: 4 exact statuses for both edge types, real dash movement, reduced motion, zoom, selection, fold, RU/UK/EN subtask context and Escape, create/cancel/focus, list retained, prune and undo linked endpoint.');
})().catch(e=>{console.error(e);process.exitCode=1;}).finally(async()=>{
  if(browser)await browser.close();
  if(server.exitCode===null&&server.signalCode===null){const end=once(server,'exit');server.kill();await end;}
  rmSync(dir,{recursive:true,force:true});
});

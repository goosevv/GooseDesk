// Run with Node after `trunk build --release` and `cargo build -p goosedesk-server`.
// Like browser-smoke.cjs, use local Playwright/Chromium or override their paths.
const assert=require('node:assert/strict');
const { once }=require('node:events');
const fs=require('node:fs');
const path=require('node:path');
const os=require('node:os');
const { spawn }=require('node:child_process');
const { chromium }=require(process.env.GOOSEDESK_TEST_PLAYWRIGHT || 'playwright');
const home=fs.mkdtempSync(path.join(os.tmpdir(),'canvas-e2e-'));
const root=path.resolve(__dirname,'../../..');
const binary=process.env.GOOSEDESK_TEST_EXE || path.join(root,'target','debug',process.platform==='win32'?'goosedesk-server.exe':'goosedesk-server');
const server=spawn(binary,[],{cwd:root,env:{...process.env,GOOSEDESK_PORT:'0',GOOSEDESK_WEB_DIR:process.env.GOOSEDESK_TEST_WEB || path.join(root,'crates','ui','dist'),GOOSEDESK_SEED_DEMO:'1',GOOSEDESK_DB_PATH:path.join(home,'qa.sqlite')},stdio:['ignore','pipe','inherit']});
(async()=>{
  let timer;
  const failed=new Promise((_,reject)=>{
    timer=setTimeout(()=>reject(Error('Local test server did not start')),5000);
    server.once('error',reject);
    server.once('exit',code=>reject(Error('Local test server stopped: '+code)));
  });
  let line;
  try { line=String((await Promise.race([once(server.stdout,'data'),failed]))[0]); }
  finally { clearTimeout(timer); }
  const url=line.match(/http:\/\/127\.0\.0\.1:\d+/)?.[0];
  assert.ok(url,'Missing loopback URL: '+line);
  let options={headless:true};
  if(process.env.GOOSEDESK_TEST_CHROMIUM_HELPER){
    const helper=(await import(process.env.GOOSEDESK_TEST_CHROMIUM_HELPER)).default;
    options={...options,executablePath:await helper.executablePath(),args:helper.args};
  } else if(process.env.GOOSEDESK_TEST_CHROMIUM){
    options={...options,executablePath:process.env.GOOSEDESK_TEST_CHROMIUM,args:['--no-sandbox','--disable-dev-shm-usage']};
  }
  const browser=await chromium.launch(options);
  try {
    const page=await browser.newPage({viewport:{width:1536,height:950}}); page.setDefaultTimeout(5000);
    const errors=[]; page.on('pageerror',e=>errors.push(String(e))); page.on('console',m=>{if(m.type()==='error')errors.push(m.text());});
    const {withNestedLanding}=require("./demo-fixture.cjs");
    const seededRevision=await withNestedLanding(page.request,url);
    await page.goto(url);
    const node=id=>page.locator('#canvas-node-'+id);
    const tv=node('demo-landing'), android=node('demo-photos');
    await tv.waitFor();
    const paint=()=>page.evaluate(()=>new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(done))));
    const box=async loc=>{const b=await loc.boundingBox();assert.ok(b);return b;};
    const W=()=>page.request.get(url+'/api/workspace').then(r=>r.json());
    const state=async id=>(await W()).projects[0].trees[0].nodes.find(n=>n.id===id);
    const grid=page.locator('.map-grid');
    await page.locator('.map-grid.canvas-ready').waitFor();
    assert.equal(await page.locator('.graph-root').count(),0);
    assert.equal(await page.locator('.connection').count(),4,'Only actual parent edges are drawn');
    const statusDot=async locator=>locator.locator('[data-status]').evaluate(el=>{
      const dot=getComputedStyle(el,'::before');
      return {color:dot.backgroundColor,shadow:dot.boxShadow,label:el.textContent};
    });
    const doing=await statusDot(tv), planned=await statusDot(android);
    assert.equal(doing.label,'В работе');assert.equal(planned.label,'В планах');
    assert.notEqual(doing.color,planned.color);assert.notEqual(doing.shadow,'none');assert.notEqual(planned.shadow,'none');
    console.log('real roots only, green glow and amber planned indicators retain text');
    await android.click();
    const before=await box(tv);
    const edgeBefore=await page.locator('.connection').evaluateAll(es=>es.map(e=>e.getAttribute('d')));
    await page.mouse.move(before.x+60,before.y+24);
    await page.mouse.down();
    // Keep this baseline exercise inside the free 12px-gap corridor.
    await page.mouse.move(before.x+90,before.y+47,{steps:6});
    await page.mouse.up();
    assert.ok((await tv.getAttribute('class')).includes('node'));
    const dragTo=await box(tv);
    assert.ok(Math.abs(dragTo.x-before.x-30)<=2,JSON.stringify({before,dragTo}));
    assert.ok(Math.abs(dragTo.y-before.y-23)<=2,JSON.stringify({before,dragTo}));
    assert.ok((await android.getAttribute('class')).includes('selected'),'drag not a click selecting dragged node');
    const edgeAfter=await page.locator('.connection').evaluateAll(es=>es.map(e=>e.getAttribute('d')));
    assert.notDeepEqual(edgeBefore,edgeAfter);
    assert.equal((await state('demo-landing')).parent_id,'demo-launch-root');
    assert.equal((await W()).revision,seededRevision);
    await page.reload();
    await tv.waitFor();
    const persisted=await box(tv);
    assert.ok(Math.abs(persisted.x-dragTo.x)<=2&&Math.abs(persisted.y-dragTo.y)<=2);
    console.log('drag offset persisted, edges updated, no accidental click or hierarchy mutation');
    // Drag a rightmost card far enough to expand map width while using Fit.
    // The application must hold the current scale rather than shrink away from the pointer.
    const far=node('qa-landing-mobile');
    await page.locator('.zoom button').last().click();
    await paint();
    const fitZoom=await page.locator('.zoom-number').textContent();
    const right=await box(far);
    await page.mouse.move(right.x+25,right.y+21);await page.mouse.down();
    await page.mouse.move(Math.min(1525,right.x+170),right.y+22,{steps:8});await page.mouse.up();
    assert.equal(await page.locator('.zoom-number').textContent(),fitZoom);


    // First zoom near centre, then choose a top-offset node once both axes can scroll.
    const g=await box(grid);
    await page.mouse.move(g.x+g.width*.55,g.y+g.height*.45);
    for(let i=0;i<5;i++){await page.mouse.wheel(0,-120);await page.waitForTimeout(45);}
    await page.waitForFunction(()=>Number.parseInt(document.querySelector('.zoom-number').textContent)>100);
    const measure=()=>page.locator('.graph').evaluate(el=>({w:el.offsetWidth,...el.getBoundingClientRect().toJSON()}));
    const b=await measure();
    const anchor={x:g.x+g.width*.67,y:g.y+g.height*.52};
    function world(rect){const z=rect.width/rect.w;return{x:(anchor.x-rect.left)/z,y:(anchor.y-rect.top)/z};}
    const old=world(b);
    await page.mouse.move(anchor.x,anchor.y); await page.mouse.wheel(0,-120); await page.waitForTimeout(145);
    const fresh=await measure(), after=world(fresh);
    assert.ok(fresh.width>b.width);
    assert.ok(Math.abs(after.x-old.x)<=2 && Math.abs(after.y-old.y)<=2,JSON.stringify({old,after,b,fresh}));
    const z=await page.locator('.zoom-number').textContent();
    await page.mouse.move(50,100);await page.mouse.wheel(0,120);await page.waitForTimeout(140);
    assert.equal(await page.locator('.zoom-number').textContent(),z);
    await page.locator('.zoom-number').click();
    await paint();
    console.log('anchored wheel zoom and outside canvas isolation passed');

    const gpan=await box(grid);
    const grab={x:gpan.x+gpan.width-110,y:gpan.y+gpan.height-125};
    const oldScroll=await grid.evaluate(el=>[el.scrollLeft,el.scrollTop]);
    const oldNodeStyle=await tv.getAttribute('style');
    await page.mouse.move(grab.x,grab.y);await page.mouse.down();
    await page.mouse.move(grab.x-52,grab.y-41,{steps:5});await page.mouse.up();
    const newScroll=await grid.evaluate(el=>[el.scrollLeft,el.scrollTop]);
    assert.deepEqual(newScroll.map((v,i)=>v-oldScroll[i]),[52,41]);
    assert.equal(await tv.getAttribute('style'),oldNodeStyle);
    console.log('blank canvas pans without moving nodes in tree coordinates');

    await tv.click({button:'right'});
    const menu=page.getByRole('menu');
    await menu.getByRole('menuitem',{name:'Добавить комментарий'}).click();
    const dialog=page.locator('.canvas-dialog');
    await dialog.locator('textarea').fill('Настоящий комментарий для QA');
    await dialog.getByRole('button',{name:'Сохранить',exact:true}).click();
    await dialog.waitFor({state:'hidden'});
    assert.equal((await state('demo-landing')).comments[0].text,'Настоящий комментарий для QA');
    const bubble=page.getByRole('button',{name:'Комментарии: 1',exact:true});
    await bubble.click();
    await page.locator('details.canvas-comments[open]').waitFor();
    await page.getByText('Настоящий комментарий для QA',{exact:true}).waitFor();
    await page.locator('.canvas-comments summary').click();
    await page.locator('details.canvas-comments[open]').waitFor({state:'hidden'});
    await bubble.press('Enter');
    await page.locator('details.canvas-comments[open]').waitFor();
    for(const format of ['markdown','prompt','changes']){
       const exported=await page.request.get(url+'/api/export?project_id=demo-launch&tree_id=demo-launch-plan&format='+format);
       assert.ok(exported.ok());assert.ok(!(await exported.text()).includes('Настоящий комментарий для QA'));
    }
    await tv.focus(); await page.keyboard.press('Shift+F10');
    await menu.waitFor(); await page.waitForFunction(()=>document.activeElement.id==='node-menu-status-trigger');
    await page.keyboard.press('ArrowDown'); await page.keyboard.press('ArrowDown'); await page.waitForFunction(()=>document.activeElement.id==='canvas-menu-1');
    await page.keyboard.press('Enter');
    await page.waitForFunction(()=>document.activeElement.name==='notes');
    await page.locator('textarea[name=notes]').fill('Заметка отдельно');
    await page.getByRole('button',{name:'Сохранить',exact:true}).click();
    await page.locator('.modal').waitFor({state:'hidden'});
    assert.equal((await state('demo-landing')).notes,'Заметка отдельно');
    assert.equal((await state('demo-landing')).comments[0].text,'Настоящий комментарий для QA');
    console.log('right click + keyboard context, separate note/comment, and focus passed');

    const del=async()=>{
        await tv.click({button:'right'});
        await menu.getByRole('menuitem',{name:'Удалить ветку'}).click();
        await dialog.getByText('Узлов будет удалено: 2').waitFor();
    };
    await del(); await dialog.getByRole('button',{name:'Отмена'}).click();
    assert.ok(await state('qa-landing-mobile'));
    await del(); await dialog.getByRole('button',{name:'Удалить',exact:true}).click();
    await dialog.waitFor({state:'hidden'});
    assert.equal(await state('demo-landing'),undefined);
    assert.equal(await state('qa-landing-mobile'),undefined);
    assert.ok(await state('demo-photos'));
    await page.getByRole('button',{name:'Отменить действие',exact:true}).click();
    await tv.waitFor();
    assert.ok(await state('qa-landing-mobile'));
    assert.equal((await state('demo-landing')).notes,'Заметка отдельно');
    assert.equal((await state('demo-landing')).comments.length,1);
    console.log('confirm subtree count, cancel, safe delete, Undo passed');

    await page.getByRole('button',{name:'Для ИИ',exact:true}).click();
    await page.getByRole('button',{name:'Вставить правки',exact:true}).click();
    await page.getByLabel('Вставьте JSON, который вернул ИИ').fill(JSON.stringify({base_revision:(await W()).revision,project_id:'demo-launch',tree_id:'demo-launch-plan',operations:[{op:'update',id:'demo-landing',title:'Test Preview'}]}));
    await page.getByRole('button',{name:'Предпросмотр',exact:true}).click();
    await page.locator('.node.affected').waitFor();
    const previewBox=await box(tv);
    await tv.click({button:'right'});assert.equal(await menu.count(),0);
    await page.mouse.move(previewBox.x+30,previewBox.y+15);
    await page.mouse.down();await page.mouse.move(previewBox.x+70,previewBox.y+25,{steps:4});await page.mouse.up();
    const afterPreviewBox=await box(tv);
    assert.equal(Math.round(afterPreviewBox.x),Math.round(previewBox.x));
    console.log('preview guards and no console errors');
    await page.getByRole('button',{name:'Отмена',exact:true}).click();
    await page.getByRole('button',{name:'Для ИИ',exact:true}).click();
    await page.locator('.zoom button').last().click();
    await paint();
    const start=await box(tv);
    const edge=await box(grid);
    const getY=async()=>tv.evaluate(el=>parseInt(el.style.top,10));
    const firstY=await getY();
    await page.mouse.move(start.x+24,start.y+25);await page.mouse.down();
    await page.mouse.move(start.x+20,edge.y+4,{steps:6});
    await page.waitForFunction(y=>parseInt(document.querySelector('#canvas-node-demo-landing').style.top,10)<Math.min(-60,y-200),firstY);
    await page.mouse.up();
    const highY=await getY();
    const raised=await box(tv);
    await page.mouse.move(raised.x+24,Math.max(edge.y+5,raised.y+26));await page.mouse.down();
    await page.mouse.move(raised.x+25,edge.y+edge.height-6,{steps:12});
    await page.waitForFunction(y=>parseInt(document.querySelector('#canvas-node-demo-landing').style.top,10)>y+1000,highY);
    await page.mouse.up();
    assert.equal((await state('demo-landing')).parent_id,'demo-launch-root');
    const multi=await W();
    multi.projects[0].trees[0].nodes.push({id:'qa-root-two',parent_id:null,title:'Независимая ветка',kind:'task',status:'done',notes:'',next_step:'',comments:[]});
    const write=await page.request.put(url+'/api/workspace',{data:multi});
    assert.ok(write.ok());
    await page.reload();
    await page.locator('.map-grid.canvas-ready').waitFor();
    await page.locator('.zoom button').last().click();
    await paint();
    await node('qa-root-two').waitFor();
    assert.equal(await page.locator('.graph-root').count(),0);
    assert.equal(await page.locator('.connection').count(),4,'New top-level node has no fake parent edge');
    assert.notEqual((await statusDot(node('qa-root-two'))).color,planned.color);
    assert.deepEqual(errors,[]);
    console.log('vertical edge auto-scroll passes original origin/bottom, plus independent root and quiet done state');
  } finally{await browser.close();}
})().catch(e=>{console.error(e.stack||e);process.exitCode=1;}).finally(async()=>{
  if(server.exitCode===null && server.pid){server.kill();await once(server,'exit');}
  fs.rmSync(home,{recursive:true,force:true});
});

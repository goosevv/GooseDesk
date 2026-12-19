// Real pointer/keyboard and SQLite-backed loopback smoke; run after trunk build.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawn } = require('node:child_process');
const { chromium } = require(process.env.GOOSEDESK_TEST_PLAYWRIGHT || 'playwright');
const { once } = require('node:events');

const root = path.resolve(__dirname, '../../..');
const temp = fs.mkdtempSync(path.join(os.tmpdir(), 'goosedesk-marquee-'));
const exe = process.env.GOOSEDESK_TEST_EXE || path.join(root, 'target/debug', process.platform === 'win32' ? 'goosedesk-server.exe' : 'goosedesk-server');
const app = spawn(exe, [], { cwd: root, env: { ...process.env, GOOSEDESK_PORT: '0', GOOSEDESK_SEED_DEMO: '0',
  GOOSEDESK_WEB_DIR: process.env.GOOSEDESK_TEST_WEB || path.join(root, 'crates/ui/dist'),
  GOOSEDESK_DB_PATH: path.join(temp, 'fixture.sqlite') }, stdio: ['ignore', 'pipe', 'inherit'] });

async function main() {
  let deadline;
  const url = await Promise.race([
    once(app.stdout, 'data').then(([x]) => String(x).match(/http:\/\/127\.0\.0\.1:\d+/)?.[0]),
    new Promise((_,reject) => { deadline=setTimeout(() => reject(Error('server not ready')), 8000); })
  ]).finally(()=>clearTimeout(deadline));
  assert.ok(url, 'local loopback is available');
  const nodes = [['a',null],['b','a'],['block',null],['far',null]].map(([id,parent_id]) => ({
    id, parent_id, title:'Card '+id, kind:'task', status:'todo', notes:'', next_step:''
  }));
  const w = await fetch(url+'/api/workspace').then(r=>r.json());
  const res = await fetch(url+'/api/workspace',{method:'PUT',headers:{'Content-Type':'application/json'},
    body:JSON.stringify({revision:w.revision,projects:[
      {id:'fixture',title:'Marquee fixture',trees:[{id:'t',title:'Map',nodes,
        links:[{id:'a-block',source_id:'a',target_id:'block'}]}]},
      {id:'other',title:'Other project',trees:[{id:'t2',title:'Other map',nodes:[{...nodes[0],id:'other-node'}]}]}
    ]})});
  assert.equal(res.status,200,await res.text());
  const baseState=await fetch(url+'/api/workspace').then(r=>r.json());
  let opts={headless:true};
  if (process.env.GOOSEDESK_TEST_CHROMIUM_HELPER) {
    const helper=(await import(process.env.GOOSEDESK_TEST_CHROMIUM_HELPER)).default;
    opts={...opts,executablePath:await helper.executablePath(),args:helper.args};
  } else if(process.env.GOOSEDESK_TEST_CHROMIUM) {
    opts={...opts,executablePath:process.env.GOOSEDESK_TEST_CHROMIUM,args:['--no-sandbox','--disable-dev-shm-usage']};
  }
  const browser=await chromium.launch(opts);
  try {
    const page=await browser.newPage({viewport:{width:1536,height:950},reducedMotion:'reduce',acceptDownloads:true});
    page.setDefaultTimeout(7000);
    const errors=[];
    page.on('pageerror',e=>errors.push(e.message));
    await page.addInitScript(()=>localStorage.setItem('goosedesk.lang','en'));
    const grid=page.locator('.map-grid');
    const undo=page.locator('#canvas-undo-group');
    const card=id=>page.locator('#canvas-node-'+id);
    const paint=()=>page.evaluate(()=>new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(done))));
    const ready=async()=>{await page.locator('.map-grid.canvas-ready').waitFor();await page.evaluate(()=>document.fonts.ready);await paint();};
    const positions=()=>page.locator('.graph .node').evaluateAll(es=>Object.fromEntries(es.map(e=>
      [e.dataset.canvasId,[parseInt(e.style.left),parseInt(e.style.top)]])));
    const selection=()=>page.locator('.node.group-selected').evaluateAll(es=>es.map(e=>e.dataset.canvasId).sort());
    const inspect=(key='goosedesk.canvas-group.1:t')=>page.evaluate(k=>JSON.parse(localStorage.getItem(k)),key);
    const geometry=()=>page.locator('.graph').evaluate(e=>{
      const r=e.getBoundingClientRect(); return {x:r.x,y:r.y,s:r.width/e.offsetWidth};
    });
    const marquee=async(from,to,key='Control',interrupt)=>{
      const r=await geometry();
      await page.keyboard.down(key);
      try {
        await page.mouse.move(r.x+from[0]*r.s,r.y+from[1]*r.s);
        await page.mouse.down();
        await page.mouse.move(r.x+to[0]*r.s,r.y+to[1]*r.s,{steps:8});
        await page.locator('.canvas-marquee-box').waitFor();
        if(interrupt) await interrupt();
      } finally {
        await page.mouse.up();
        await page.keyboard.up(key);
      }
      await paint();
    };
    const move=async(id,delta,interrupt)=>{
      const r=await card(id).boundingBox();
      const {s}=await geometry();
      await page.mouse.move(r.x+r.width*.5,r.y+r.height*.54);
      await page.mouse.down();
      try {
        await page.mouse.move(r.x+r.width*.5+delta[0]*s,r.y+r.height*.54+delta[1]*s,{steps:8});
        if(interrupt) await interrupt();
      } finally {await page.mouse.up();}
      await paint();
    };
    const expectedDelta=(after,before,id)=>after[id].map((v,i)=>v-before[id][i]);
    const following=async(before)=>{
      const after=await positions();
      const delta=expectedDelta(after,before,'a');
      assert.notDeepEqual(delta,[0,0]);
      assert.deepEqual(expectedDelta(after,before,'b'),delta,'relative geometry must remain exact');
      assert.deepEqual(after.block,before.block);
      assert.deepEqual(after.far,before.far);
      return [after,delta];
    };
    const makeExact = {a:[250,135],b:[250,250],block:[590,210],far:[915,470]};
    await page.goto(url); await ready();
    await page.evaluate(({base,targets})=>{
      for(const [id,pos] of Object.entries(targets)) {
        const next=pos.map((v,i)=>v-base[id][i]);
        localStorage.setItem('goosedesk.canvas.1:t:'+id,next.join(','));
      }
    },{base:await positions(),targets:makeExact});
    await page.reload(); await ready();
    assert.deepEqual(await positions(),makeExact);
    assert.deepEqual(await selection(),[]);
    await card('a').click({modifiers:['Control']});
    assert.deepEqual(await selection(),[],'Control click does not add cards');
    await marquee([200,95],[323,247]); // Intersect each card partially; don't enclose either.
    assert.deepEqual(await selection(),['a','b']);
    assert.deepEqual(await page.locator('.node[aria-pressed=true]').evaluateAll(es=>es.map(e=>e.dataset.canvasId).sort()),['a','b']);
    assert.equal(await page.locator('.canvas-marquee-box').count(),0);
    assert.equal(await inspect(),null,'selection alone is never persisted');
    const edges=await page.locator('path.connection').evaluateAll(es=>es.map(e=>e.getAttribute('d')));
    await move('b',[85,80]);
    const [first,firstDelta]=await following(makeExact);
    assert.deepEqual(firstDelta,[85,80]);
    assert.notDeepEqual(await page.locator('path.connection').evaluateAll(es=>es.map(e=>e.getAttribute('d'))),edges);
    assert.equal(await page.locator('path[data-edge-type=parent]').count(),1);
    assert.equal(await page.locator('path[data-edge-type=supplementary]').count(),1);
    const record=await inspect();
    assert.deepEqual(Object.keys(record.offsets),['a','b'],'only participants are persisted in one record');
    assert.deepEqual(await fetch(url+'/api/workspace').then(r=>r.json()),baseState,'moving does not edit graph, links or revision');
    await page.reload(); await ready();
    assert.deepEqual(await positions(),first);
    assert.deepEqual(await selection(),[]);
    await undo.click();
    assert.deepEqual(await positions(),makeExact,'one local undo restores the complete group after reload');
    await undo.waitFor({state:'hidden'});

    await marquee([310,299],[200,98],'Meta'); // Reverse-direction macOS equivalent.
    assert.deepEqual(await selection(),['a','b']);
    const saved=await inspect();
    await move('a',[330,12], async()=>{
      await following(makeExact);
      await page.keyboard.press('Escape');
    });
    assert.deepEqual(await positions(),makeExact,'Escape restores all placements before releasing the pointer');
    assert.deepEqual(await inspect(),saved);
    await marquee([865,205],[370,345],'Control',()=>page.keyboard.press('Escape'));
    assert.deepEqual(await selection(),['a','b'],'cancelled marquee does not replace the previous set');

    await move('a',[330,12]);
    const [near,collision]=await following(makeExact);
    assert.notDeepEqual(collision,[330,12],'group must not drop onto stationary card');
    const gap=await card('a').evaluate(el=>{
      const a=el.getBoundingClientRect(),b=document.querySelector('#canvas-node-block').getBoundingClientRect();
      return Math.max(b.left-a.right,a.left-b.right,b.top-a.bottom,a.top-b.bottom);
    });
    assert.ok(gap>5,'collision resolution leaves a real gap');
    await grid.focus(); await page.keyboard.press('Control+z');
    assert.deepEqual(await positions(),makeExact);

    await page.locator('.zoom [aria-label="Zoom out"]').click();
    await paint();
    await move('b',[80,150]);
    const [scaled,atZoom]=await following(makeExact);
    assert.ok(atZoom.every((v,i)=>Math.abs(v-[80,150][i])<=1),JSON.stringify(atZoom));
    assert.notDeepEqual(scaled,near);
    await undo.click();
    assert.deepEqual(await positions(),makeExact);
    // Existing single-card movement must not be hidden by an older durable group offset.
    await page.keyboard.press('Escape');
    assert.deepEqual(await selection(),[]);
    await move('a',[-66,4]);
    const one=await positions();
    assert.notDeepEqual(one.a,makeExact.a);
    assert.deepEqual(one.b,makeExact.b);
    await page.reload(); await ready();
    assert.deepEqual(await positions(),one);

    await card('a').focus();
    await page.keyboard.press('Shift+Space');
    await card('b').focus();
    await page.keyboard.press('Shift+Space');
    assert.deepEqual(await selection(),['a','b']);
    await page.keyboard.press('ArrowDown');
    await following(one);
    await grid.focus();
    await page.keyboard.press('Control+z');
    assert.deepEqual(await positions(),one);
    const panBefore=await grid.evaluate(el=>[el.scrollLeft,el.scrollTop]);
    const g=await grid.boundingBox();
    await page.mouse.move(g.x+100,g.y+200);
    await page.mouse.down();await page.mouse.move(g.x+45,g.y+155,{steps:6});await page.mouse.up();await paint();
    assert.notDeepEqual(await grid.evaluate(el=>[el.scrollLeft,el.scrollTop]),panBefore,'ordinary blank drag still pans');
    assert.deepEqual(await selection(),[]);

    await card('a').focus(); await page.keyboard.press('Shift+Space');
    await card('b').focus(); await page.keyboard.press('Shift+Space');
    const beforeFailure=await inspect();
    await page.evaluate(()=>{
      const native=Storage.prototype.setItem;
      Storage.prototype.setItem=function(key,value){
        if(key.startsWith('goosedesk.canvas-group.')) throw new DOMException('Synthetic failure','QuotaExceededError');
        return native.call(this,key,value);
      };
    });
    await move('b',[65,130]);
    assert.deepEqual(await positions(),one,'failed one-write persistence rolls back the entire group');
    assert.deepEqual(await inspect(),beforeFailure);
    await page.getByText('Could not save the move.',{exact:false}).waitFor();
    await page.reload(); await ready();
    await card('a').focus(); await page.keyboard.press('Shift+Space');
    await card('b').focus(); await page.keyboard.press('Shift+Space');
    await move('b',[30,125],async()=>{
      // Change one underlying position as if another window wrote during the gesture.
      await page.evaluate(()=>{
        const key='goosedesk.canvas-group.1:t';
        const data=JSON.parse(localStorage.getItem(key)); data.offsets.b[1]+=1;
        localStorage.setItem(key,JSON.stringify(data));
      });
    });
    assert.deepEqual(await positions(),one,'an intervening placement rejects the whole group edit');
    assert.deepEqual((await inspect()).offsets.a,beforeFailure.offsets.a);
    await page.getByRole('button',{name:'Other project',exact:true}).click();
    await card('other-node').waitFor();
    assert.deepEqual(await selection(),[]);
    await page.getByRole('button',{name:'Marquee fixture',exact:true}).click();
    await card('a').waitFor();
    assert.deepEqual(await selection(),[]);
    await card('a').focus(); await page.keyboard.press('Shift+Space');
    await card('b').focus(); await page.keyboard.press('Shift+Space');
    assert.deepEqual(await selection(),['a','b']);
    await page.getByRole('button',{name:'For AI',exact:true}).click();
    await page.getByRole('button',{name:'Paste changes',exact:true}).click();
    await page.locator('.patch-input').fill(JSON.stringify({base_revision:baseState.revision,project_id:'fixture',tree_id:'t',
      operations:[{op:'update',id:'a',title:'Preview-only change'}]}));
    await page.getByRole('button',{name:'Preview',exact:true}).click();
    await page.locator('.preview-banner').waitFor();
    assert.deepEqual(await selection(),[],'preview neither retains nor applies an editable selection');
    await card('a').focus(); await page.keyboard.press('Shift+Space');
    assert.deepEqual(await selection(),[]);
    assert.deepEqual(await fetch(url+'/api/workspace').then(r=>r.json()),baseState);
    await page.locator('.preview-banner').getByRole('button',{name:'Cancel',exact:true}).click();
    await ready();
    const beforeGroup=await positions();
    await card('a').focus();await page.keyboard.press('Shift+Space');
    await card('b').focus();await page.keyboard.press('Shift+Space');
    await page.keyboard.press('ArrowUp');
    const [newerLayout]=await following(beforeGroup);
    await card('a').press('Shift+F10');
    await page.getByRole('menuitem',{name:'Branch from list',exact:true}).click();
    await page.locator('#branch-list-input').fill('Inserted after group drag');
    await page.locator('#branch-list-insert').click();
    await page.locator('.branch-list').waitFor({state:'hidden'});
    const current=await fetch(url+'/api/workspace').then(r=>r.json());
    const fresh=current.projects[0].trees[0].nodes.find(n=>n.title==='Inserted after group drag');
    assert.ok(fresh); await card(fresh.id).waitFor();
    await page.waitForFunction(()=>document.querySelector('[aria-keyshortcuts="Control+Z Meta+Z"]:not(:disabled)'));
    await grid.focus();
    const ignored=await grid.evaluate(el=>[ {altKey:true},{shiftKey:true},{repeat:true},{key:'y'} ].map(opts=>el.dispatchEvent(new KeyboardEvent('keydown',{key:'z',code:'KeyZ',ctrlKey:true,bubbles:true,cancelable:true,...opts}))));
    assert.deepEqual(ignored,[true,true,true,true],'modifiers, repeats, and QWERTZ Ctrl+Y are not consumed');
    assert.deepEqual(await fetch(url+'/api/workspace').then(r=>r.json()),current,'ignored chords cannot undo a workspace edit');
    const usedRussian=!await grid.evaluate(el=>el.dispatchEvent(new KeyboardEvent('keydown',{key:'я',code:'KeyZ',ctrlKey:true,bubbles:true,cancelable:true})));
    assert.equal(usedRussian,true,'Russian/Ukrainian layout still reaches the same Undo');
    await card(fresh.id).waitFor({state:'detached'});
    assert.deepEqual(await positions(),newerLayout,'newer insertion wins over stale persisted layout Undo');
    await page.waitForFunction(()=>document.querySelector('[aria-keyshortcuts="Control+Z Meta+Z"]:disabled'));
    await grid.focus(); await page.keyboard.press('Control+z');
    assert.deepEqual(await positions(),beforeGroup,'previous layout action is still available');
    const notConsumed=await grid.evaluate(el=>el.dispatchEvent(new KeyboardEvent('keydown',{key:'z',code:'KeyZ',ctrlKey:true,bubbles:true,cancelable:true})));
    assert.equal(notConsumed,true,'no default prevention when Undo is unavailable');
    assert.deepEqual(errors,[]);
    console.log('PASS: rectangle intersection, Ctrl/Meta, zoom, individual/group layouts, collisions, Escape, layout undo/reload, keyboard, panning, write failure, stale positions and project switch');
  } finally {await browser.close();}
}

main().catch(error=>{console.error(error);process.exitCode=1;}).finally(async()=>{
  app.kill(); await once(app,'exit').catch(()=>{}); fs.rmSync(temp,{recursive:true,force:true});
});

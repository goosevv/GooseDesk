// Uses the shipped WASM and an isolated GooseDesk API/database; no external traffic.
const assert = require('node:assert/strict');
const { spawn } = require('node:child_process');
const { once } = require('node:events');
const { mkdtempSync, rmSync } = require('node:fs');
const { tmpdir } = require('node:os');
const { join, resolve } = require('node:path');
const { chromium } = require(process.env.GOOSEDESK_TEST_PLAYWRIGHT || 'playwright');

const root=resolve(__dirname,'../../..');
const temp=mkdtempSync(join(tmpdir(),'goosedesk-blank-menu-'));
const web=process.env.GOOSEDESK_TEST_WEB || join(root,'crates/ui/dist');
const binary=process.env.GOOSEDESK_TEST_EXE || join(root,'target/debug',process.platform==='win32'?'goosedesk-server.exe':'goosedesk-server');
const server=spawn(binary,[],{cwd:root,env:{...process.env,GOOSEDESK_PORT:'0',GOOSEDESK_SEED_DEMO:'0',
  GOOSEDESK_DB_PATH:join(temp,'test.sqlite'),GOOSEDESK_WEB_DIR:web},stdio:['ignore','pipe','inherit']});
const node=(id,parent_id,title,comments=[])=>({id,parent_id,title,kind:'task',status:'todo',notes:'',next_step:'',comments});
const fixture={revision:0,projects:[
  {id:'p',title:'Populated project',trees:[{id:'t',title:'Test map',nodes:[
    node('a',null,'Existing root',[{id:'b',text:'Original comment'}]),node('c','a','Original child')
  ]}]},
  {id:'empty',title:'Empty project',trees:[{id:'blank',title:'Empty map',nodes:[]}]}
]};
const labels={
  ru:['Действия на карте','Создать узел','Действия с узлом','Название','Сохранить'],
  uk:['Дії на карті','Створити вузол','Дії з вузлом','Назва','Зберегти'],
  en:['Map actions','Create node','Node actions','Title','Save']
};
let browser;
(async()=>{
  let timer;
  let line;
  try {
    line=String((await Promise.race([once(server.stdout,'data'),new Promise((_,reject)=>{
      timer=setTimeout(()=>reject(Error('Local test server did not start')),6000);
      server.once('exit',code=>reject(Error('Local test server stopped: '+code)));
    })]))[0]);
  } finally {clearTimeout(timer);}
  const url=line.match(/http:\/\/127\.0\.0\.1:\d+/)?.[0];
  assert.ok(url,line);
  const seed=await fetch(url+'/api/workspace',{method:'PUT',headers:{'Content-Type':'application/json'},body:JSON.stringify(fixture)});
  assert.equal(seed.status,200,await seed.text());
  const ws=()=>fetch(url+'/api/workspace').then(r=>r.json());
  let launch={headless:true};
  if(process.env.GOOSEDESK_TEST_CHROMIUM) launch={...launch,executablePath:process.env.GOOSEDESK_TEST_CHROMIUM,args:['--no-sandbox','--disable-dev-shm-usage']};
  browser=await chromium.launch(launch);
  for(const lang of Object.keys(labels)){
    const page=await browser.newPage({viewport:{width:1100,height:740},reducedMotion:'reduce'});
    page.setDefaultTimeout(5000);
    const errors=[]; page.on('pageerror',e=>errors.push(e.message));
    await page.addInitScript(lang=>localStorage.setItem('goosedesk.lang',lang),lang);
    await page.goto(url);
    const grid=page.locator('.map-grid.canvas-ready#map-background');
    await grid.waitFor();
    const existing=page.locator('#canvas-node-a');
    await existing.click();
    await page.locator('#canvas-node-a.selected').waitFor();
    const [mapLabel,createLabel,nodeLabel,titleLabel,saveLabel]=labels[lang];
    const mapMenu=page.getByRole('menu',{name:mapLabel,exact:true});
    const nodeMenu=page.getByRole('menu',{name:nodeLabel,exact:true});
    const dialog=page.getByRole('dialog',{name:createLabel,exact:true});
    const bounds=await grid.boundingBox();
    const target={x:bounds.x+30,y:bounds.y+bounds.height-30};
    const show=async()=>{
      await page.mouse.click(target.x,target.y,{button:'right'});
      await mapMenu.waitFor();
      await page.waitForFunction(()=>document.activeElement.id==='map-menu-create-node');
    };
    const revision=(await ws()).revision;
    await show();
    const menuRect=await mapMenu.boundingBox();
    assert.ok(menuRect.x>=0&&menuRect.x+menuRect.width<=1100&&menuRect.y>=0&&menuRect.y+menuRect.height<=740);
    assert.equal(await mapMenu.getByRole('menuitem').count(),1);
    assert.equal(await mapMenu.getByRole('menuitem',{name:createLabel}).count(),1);
    assert.equal(await dialog.isVisible(),false);
    assert.equal((await ws()).revision,revision);
    await page.keyboard.press('Escape');
    await mapMenu.waitFor({state:'hidden'});
    await page.waitForFunction(()=>document.activeElement.id==='map-background');
    await grid.press('Shift+F10');
    await mapMenu.waitFor();
    await page.waitForFunction(()=>document.activeElement.id==='map-menu-create-node');
    await page.keyboard.press('Enter');
    await dialog.waitFor();
    await page.waitForFunction(()=>document.activeElement.name==='title');
    assert.equal(await dialog.locator('select[name=parent]').inputValue(),'');
    assert.equal(await dialog.locator('select[name=parent] option[value=a]').count(),1);
    await page.keyboard.press('Escape');
    await dialog.waitFor({state:'hidden'});
    await page.waitForFunction(()=>document.activeElement.id==='map-background');
    await page.locator('#canvas-node-a.selected').waitFor();
    assert.equal((await ws()).revision,revision);

    await existing.click({button:'right'});
    await nodeMenu.waitFor();
    assert.equal(await mapMenu.isVisible(),false);
    await page.keyboard.press('Escape');
    await nodeMenu.waitFor({state:'hidden'});
    await page.locator('.canvas-comment-bubble').click({button:'right'});
    assert.equal(await mapMenu.isVisible(),false);
    await page.locator('#fold-a').click({button:'right'});
    assert.equal(await mapMenu.isVisible(),false);

    // A genuine left drag on the same background still pans, not opens a menu.
    const scroll=await grid.evaluate(e=>e.scrollLeft);
    await page.mouse.move(target.x,target.y);
    await page.mouse.down();
    await page.mouse.move(target.x-25,target.y,{steps:5});
    await page.mouse.up();
    assert.ok(await grid.evaluate(e=>e.scrollLeft)>scroll);
    assert.equal(await mapMenu.isVisible(),false);

    await show();
    await mapMenu.getByRole('menuitem',{name:createLabel}).click();
    await dialog.getByRole('textbox',{name:titleLabel,exact:true}).fill('New top-level '+lang);
    await dialog.getByRole('button',{name:saveLabel,exact:true}).click();
    await dialog.waitFor({state:'hidden'});
    const saved=await ws();
    assert.equal(saved.revision,revision+1);
    const nodes=saved.projects[0].trees[0].nodes;
    assert.equal(nodes.find(n=>n.title==='New top-level '+lang).parent_id,null);
    assert.equal(nodes.find(n=>n.id==='c').parent_id,'a');
    assert.deepEqual(nodes.find(n=>n.id==='a').comments,fixture.projects[0].trees[0].nodes[0].comments);

    if(lang==='en'){
      await page.getByRole('button',{name:/Empty project/}).click();
      const empty=page.locator('.empty.mini#map-background');
      await empty.waitFor();
      await empty.click({button:'right'});
      await mapMenu.getByRole('menuitem',{name:createLabel}).click();
      await dialog.getByRole('textbox',{name:titleLabel,exact:true}).fill('First node');
      await dialog.getByRole('button',{name:saveLabel,exact:true}).click();
      await dialog.waitFor({state:'hidden'});
      await grid.waitFor();
      const first=(await ws()).projects[1].trees[0].nodes[0];
      assert.equal(first.title,'First node');
      assert.equal(first.parent_id,null);
    }
    assert.deepEqual(errors,[]);
    await page.close();
  }
  console.log('PASS: blank canvas on RU/UK/EN, mouse and keyboard, focus restore, no writes on cancel, direct root save, first node in empty tree, old node menu and map panning.');
})().catch(e=>{console.error(e);process.exitCode=1}).finally(async()=>{
  if(browser) await browser.close();
  if(server.exitCode===null && server.signalCode===null){const exited=once(server,'exit');server.kill();await exited;}
  rmSync(temp,{recursive:true,force:true});
});

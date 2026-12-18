// Real local UI downloads. Synthetic content and a temporary database only.
const assert=require('node:assert/strict');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {mkdtempSync,readFileSync,rmSync}=require('node:fs');
const {tmpdir}=require('node:os');
const {join,resolve}=require('node:path');
const {chromium}=require(process.env.GOOSEDESK_TEST_PLAYWRIGHT||'playwright');
const root=resolve(__dirname,'../../..');
const dir=mkdtempSync(join(tmpdir(),'goosedesk-export-options-'));
const server=spawn(process.env.GOOSEDESK_TEST_EXE||join(root,'target/debug',process.platform==='win32'?'goosedesk-server.exe':'goosedesk-server'),[],{
  cwd:root,env:{...process.env,GOOSEDESK_PORT:'0',GOOSEDESK_SEED_DEMO:'0',GOOSEDESK_DB_PATH:join(dir,'export.sqlite'),
    GOOSEDESK_WEB_DIR:process.env.GOOSEDESK_TEST_WEB||join(root,'crates/ui/dist')},stdio:['ignore','pipe','inherit'],
});
const treeName='Tree name canary',cardTitle='Preserved task';
const node=(id,parent_id,title,status)=>({id,parent_id,title,status,kind:'task',notes:id==='root'?'Preserved note':'',next_step:'',
  comments:id==='root'?[{id:'comment',text:'PRIVATE_CANARY'}]:[]});
const fixture={revision:0,projects:[{id:'p',title:'Local project',trees:[{id:'t',title:treeName,nodes:[
  node('root',null,'Root card','todo'),node('child','root',cardTitle,'doing'),node('blue','root','Frozen card','frozen'),
  node('done','child','Fourth card','done'),
],links:[{id:'extra',source_id:'child',target_id:'blue'}]}]}]};
const labels={
  en:['Export tree','Export settings','Tree name','Task statuses','PNG theme','Match app','Light','Dark'],
  ru:['Экспорт дерева','Настройки экспорта','Название дерева','Статусы задач','Тема PNG','Как в приложении','Светлая','Тёмная'],
  uk:['Експорт дерева','Налаштування експорту','Назва дерева','Статуси завдань','Тема PNG','Як у застосунку','Світла','Темна'],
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
  const put=async value=>{
    const r=await fetch(url+'/api/workspace',{method:'PUT',headers:{'Content-Type':'application/json'},body:JSON.stringify(value)});
    assert.equal(r.status,200,await r.text());
  };
  const canonical=()=>fetch(url+'/api/export?project_id=p&tree_id=t&format=markdown').then(r=>r.text());
  const prompt=()=>fetch(url+'/api/export?project_id=p&tree_id=t&format=prompt').then(r=>r.text());
  assert.deepEqual((await ws()).projects,[]);
  await put(fixture);
  const clean=await ws(), original=await canonical(), originalPrompt=await prompt();
  assert.match(original,/# Local project \/ Tree name canary/);
  assert.match(original,/; doing\)/);
  assert.match(originalPrompt,/Tree name canary/);
  const scoped=await fetch(url+'/api/export?project_id=p&tree_id=t&format=tree_markdown&scope_node_id=child&include_tree_title=false&include_statuses=false');
  assert.equal(scoped.status,200);
  const branch=await scoped.text();
  assert.match(branch,/Scope node ID: `child`/);
  assert.match(branch,/Preserved task `child` \(parent `null`; task\)/);
  assert.match(branch,/Fourth card `done` \(parent `child`; task\)/);
  assert.doesNotMatch(branch,/Root card|Frozen card|Tree name canary|; (?:todo|doing|frozen|done)\)/);
  browser=await chromium.launch({headless:true,...(process.env.GOOSEDESK_TEST_CHROMIUM?{executablePath:process.env.GOOSEDESK_TEST_CHROMIUM,args:['--no-sandbox','--disable-dev-shm-usage']}:{})});
  for(const [lang,[label,settings,tree,status,theme,current,light,dark]] of Object.entries(labels)){
    const appTheme=lang==='uk'?'dark':'light';
    const page=await browser.newPage({acceptDownloads:true,viewport:{width:1120,height:790},reducedMotion:'reduce'});
    page.setDefaultTimeout(6500);
    const errors=[];page.on('pageerror',e=>errors.push(e.message));
    const exportUrls=[];page.on('request',r=>{if(new URL(r.url()).pathname==='/api/export')exportUrls.push(new URL(r.url()));});
    await page.addInitScript(({lang, appTheme})=>{
      localStorage.setItem('goosedesk.lang',lang);
      localStorage.setItem('goosedesk.theme',appTheme);
    },{lang,appTheme});
    await page.goto(url);
    await page.locator('.map-grid.canvas-ready').waitFor();
    const trigger=page.getByRole('button',{name:label,exact:true});
    const group=page.getByRole('group',{name:settings,exact:true});
    const title=group.getByRole('checkbox',{name:tree,exact:true});
    const statuses=group.getByRole('checkbox',{name:status,exact:true});
    const palette=group.getByRole('combobox',{name:theme,exact:true});
    const open=async()=>{await trigger.click();await group.waitFor();};
    const close=async()=>{await page.keyboard.press('Escape');await group.waitFor({state:'hidden'});};
    const get=async(format,already=false)=>{
      if(!already)await open();
      const [d]=await Promise.all([page.waitForEvent('download'),page.locator('[data-export-format="'+format+'"]').click()]);
      assert.equal(await d.failure(),null);
      return {name:d.suggestedFilename(),bytes:readFileSync(await d.path())};
    };
    const decode=async(png,box)=>page.evaluate(async({png,box})=>{
      const image=await createImageBitmap(new Blob([Uint8Array.from(png)],{type:'image/png'}));
      const c=document.createElement('canvas');c.width=image.width;c.height=image.height;
      const ctx=c.getContext('2d',{willReadFrequently:true});ctx.drawImage(image,0,0);image.close();
      const [x,y,w,h]=box||[0,0,c.width,c.height];
      const rgba=ctx.getImageData(x,y,w,h).data;
      const digest=await crypto.subtle.digest('SHA-256',rgba);
      return {size:[c.width,c.height],hash:[...new Uint8Array(digest)],corner:[...rgba.slice(0,4)]};
    },{png:[...png],box});
    await trigger.press('Enter');
    await group.waitFor();
    assert.equal(await title.isChecked(),true);
    assert.equal(await statuses.isChecked(),true);
    assert.equal(await palette.inputValue(),'auto');
    for(const word of [current,light,dark])assert.equal(await palette.getByRole('option',{name:word,exact:true}).count(),1);
    await page.keyboard.press('Tab');
    assert.equal(await title.evaluate(e=>e===document.activeElement),true);
    await page.keyboard.press('Space');
    assert.equal(await title.isChecked(),false);
    const titleOff=await get('markdown',true);
    assert.equal(titleOff.name,'GooseDesk.md');
    assert.doesNotMatch(titleOff.bytes.toString(),/Tree name canary/);
    assert.match(titleOff.bytes.toString(),/; doing\)/,'the two flags are independent');
    const custom=exportUrls.at(-1).searchParams;
    assert.equal(custom.get('format'),'tree_markdown');
    assert.equal(custom.get('include_tree_title'),'false');
    assert.equal(custom.get('include_statuses'),'true');

    await open();
    await title.check();
    await statuses.uncheck();
    const noStatuses=await get('markdown',true);
    assert.equal(noStatuses.name,'GooseDesk - '+treeName+'.md');
    assert.match(noStatuses.bytes.toString(),/# Local project \/ Tree name canary/);
    assert.match(noStatuses.bytes.toString(),/Preserved task `child` \(parent `root`; task\)/);
    assert.match(noStatuses.bytes.toString(),/Preserved note/);
    assert.doesNotMatch(noStatuses.bytes.toString(),/; (?:todo|doing|frozen|done)\)|PRIVATE_CANARY/);

    await open();
    await statuses.check();
    const defaultFile=await get('markdown',true);
    assert.equal(defaultFile.bytes.toString(),original,'default file and canonical Markdown are identical');
    assert.equal(exportUrls.at(-1).searchParams.get('format'),'markdown');
    const defaultPng=await get('png');
    const standard=await decode(defaultPng.bytes);
    assert.deepEqual(standard.corner,appTheme==='dark'?[29,30,33,255]:[243,248,255,255]);

    await open();
    await title.uncheck();
    await statuses.uncheck();
    await palette.selectOption(appTheme==='dark'?'light':'dark');
    const minimal=await get('png',true);
    assert.equal(minimal.name,'GooseDesk.png');
    const full=await decode(minimal.bytes);
    assert.deepEqual(full.size,standard.size,'options do not affect geometry');
    assert.deepEqual(full.corner,appTheme==='dark'?[243,248,255,255]:[29,30,33,255]);
    assert.equal(await page.locator('.desk').getAttribute('data-theme'),appTheme,'PNG theme does not change app theme');

    await page.reload();
    await open();
    assert.equal(await statuses.isChecked(),false,'local preferences survive navigation/reload');
    assert.equal(await title.isChecked(),false);
    assert.equal(await palette.inputValue(),appTheme==='dark'?'light':'dark');
    await close();
    await page.waitForFunction(()=>document.activeElement?.classList.contains('tree-export-trigger'));

    if(lang==='uk'){
      await open();
      await page.locator('[data-export-format=region]').click();
      const preview=page.locator('.tree-export-preview');
      await preview.waitFor();
      await preview.press('ArrowRight');
      const [d]=await Promise.all([page.waitForEvent('download'),page.locator('[data-export-format=crop-download]').click()]);
      assert.equal(await d.failure(),null);
      assert.equal(d.suggestedFilename(),'GooseDesk (crop).png');
      const [w,h]=full.size;
      const x=Math.floor(.275*w), y=Math.floor(.25*h), rx=Math.ceil(.775*w), by=Math.ceil(.75*h);
      const expected=await decode(minimal.bytes,[x,y,rx-x,by-y]);
      const cropped=await decode(readFileSync(await d.path()));
      assert.deepEqual(cropped.size,[rx-x,by-y]);
      assert.deepEqual(cropped.hash,expected.hash,'crop uses exactly the chosen full image pixels');
    }
    assert.deepEqual(await ws(),clean,'export does not write workspace');
    assert.equal(await canonical(),original,'AI Markdown ignores file options');
    assert.equal(await prompt(),originalPrompt,'AI prompt ignores file options');

    if(lang==='uk'){
      const altered=structuredClone(clean);
      altered.projects[0].trees[0].title='Hidden new title';
      for(const n of altered.projects[0].trees[0].nodes)n.status=n.status==='todo'?'done':'todo';
      await put(altered);
      await page.reload();
      const neutral=await get('png');
      assert.deepEqual(neutral.bytes,minimal.bytes,'hidden title, status text, dots, colors, and dash patterns have no raster effect');
    }
    assert.deepEqual(errors,[]);
    await page.close();
  }
  console.log('PASS: localized export settings, independent Markdown flags and unchanged AI exports, PNG theme and exact crop, neutral no-status rendering, keyboard, local preferences.');
})().catch(e=>{console.error(e);process.exitCode=1;}).finally(async()=>{
  if(browser)await browser.close();
  if(server.exitCode===null&&server.signalCode===null){const end=once(server,'exit');server.kill();await end;}
  rmSync(dir,{recursive:true,force:true});
});

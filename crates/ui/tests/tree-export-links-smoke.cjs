// Positive raster proof for current-tree supplementary edges, and a privacy
// control proving that foreign linked project contents are never rendered.
const assert=require('node:assert/strict');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {mkdtempSync,readFileSync,rmSync}=require('node:fs');
const {tmpdir}=require('node:os');
const {join,resolve}=require('node:path');
const {chromium}=require(process.env.GOOSEDESK_TEST_PLAYWRIGHT||'playwright');
const root=resolve(__dirname,'../../..');
const dir=mkdtempSync(join(tmpdir(),'goosedesk-png-links-'));
const bin=process.env.GOOSEDESK_TEST_EXE||join(root,'target/debug',process.platform==='win32'?'goosedesk-server.exe':'goosedesk-server');
const dist=process.env.GOOSEDESK_TEST_WEB||join(root,'crates/ui/dist');
const server=spawn(bin,[],{cwd:root,env:{...process.env,GOOSEDESK_PORT:'0',GOOSEDESK_DB_PATH:join(dir,'png.sqlite'),
  GOOSEDESK_WEB_DIR:dist,GOOSEDESK_SEED_DEMO:'0'},stdio:['ignore','pipe','inherit']});
const node=(id,parent_id,title,status,extra={})=>({id,parent_id,title,kind:'task',status,notes:'',next_step:'',...extra});
const data={revision:0,projects:[
  {id:'map',title:'Synthetic local map',trees:[{id:'t',title:'Synthetic export tree',nodes:[
    node('root',null,'Root','done'),
    node('from','root','Start','todo',{linked_project_id:'elsewhere'}),
    node('to','root','Destination','frozen'),
  ],links:[{id:'probe-link',source_id:'from',target_id:'to'}]}]},
  {id:'elsewhere',title:'PRIVATE LINKED PROJECT',trees:[{id:'outside-t',title:'PRIVATE TREE',nodes:[
    node('outside-root',null,'PRIVATE NODE','doing',{notes:'PRIVATE NOTES CANARY'}),
  ]}]},
]};
const sourceSize=[1378,856];
// Layout outside the right edge of every card or parent edge. The outward
// midpoint of the supplementary arc crosses here, even while folded onscreen.
const edgeRegion=[618*2,180*2,39*2,120*2];
const arrowRegion=[611*2,304*2,5*2,7*2];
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
  const put=async current=>{
    const response=await fetch(url+'/api/workspace',{method:'PUT',headers:{'Content-Type':'application/json'},body:JSON.stringify(current)});
    assert.equal(response.status,200,await response.text());
  };
  assert.deepEqual((await ws()).projects,[],'only update a fresh test workspace');
  await put(data);
  let launch={headless:true};
  if(process.env.GOOSEDESK_TEST_CHROMIUM)launch={...launch,executablePath:process.env.GOOSEDESK_TEST_CHROMIUM,args:['--no-sandbox','--disable-dev-shm-usage']};
  browser=await chromium.launch(launch);
  const page=await browser.newPage({viewport:{width:1120,height:790},reducedMotion:'reduce',acceptDownloads:true});
  page.setDefaultTimeout(6500);
  const errors=[];
  page.on('pageerror',e=>errors.push(e.message));
  await page.addInitScript(()=>{
    localStorage.setItem('goosedesk.lang','en');
    localStorage.setItem('goosedesk.theme','light');
  });
  const trigger=page.getByRole('button',{name:'Export tree',exact:true});
  const open=async format=>{await trigger.click();await page.locator('[data-export-format="'+format+'"]').click();};
  const full=async()=>{
    const download=page.waitForEvent('download');
    await open('png');
    const output=await download;
    assert.equal(await output.failure(),null);
    const png=readFileSync(await output.path());
    assert.equal(png.subarray(0,8).toString('hex'),'89504e470d0a1a0a');
    return {png,size:[png.readUInt32BE(16),png.readUInt32BE(20)]};
  };
  const count=async(png,color,region)=>page.evaluate(async({png,color,region})=>{
    const bitmap=await createImageBitmap(new Blob([Uint8Array.from(png)],{type:'image/png'}));
    const c=document.createElement('canvas');
    c.width=bitmap.width;c.height=bitmap.height;
    const ctx=c.getContext('2d',{willReadFrequently:true});
    ctx.drawImage(bitmap,0,0);bitmap.close();
    const rgba=ctx.getImageData(...(region||[0,0,c.width,c.height])).data;
    let matched=0;
    for(let i=0;i<rgba.length;i+=4)if(rgba[i]===color[0]&&rgba[i+1]===color[1]&&rgba[i+2]===color[2])matched++;
    return matched;
  },{png:[...png],color,region});
  const crop=async()=>{
    await open('region');
    const preview=page.locator('.tree-export-preview');
    await preview.waitFor();
    const bounds=await preview.boundingBox();
    const [x,y,w,h]=edgeRegion;
    const [sw,sh]=sourceSize;
    await page.mouse.move(bounds.x+bounds.width*x/sw,bounds.y+bounds.height*y/sh);
    await page.mouse.down();
    await page.mouse.move(bounds.x+bounds.width*(x+w)/sw,bounds.y+bounds.height*(y+h)/sh,{steps:8});
    await page.mouse.up();
    const download=page.waitForEvent('download');
    await page.locator('[data-export-format="crop-download"]').click();
    const output=await download;
    assert.equal(await output.failure(),null);
    const png=readFileSync(await output.path());
    return {png,size:[png.readUInt32BE(16),png.readUInt32BE(20)]};
  };
  const blue=[58,104,165], yellow=[137,105,0], green=[40,115,70], inkMuted=[75,96,123];
  await page.goto(url);
  await page.locator('#canvas-node-to').waitFor();
  const visible=page.locator('.supplementary-connection[data-edge-target="to"]');
  await visible.waitFor({state:'attached'});
  assert.equal(await visible.getAttribute('marker-end'),'url(#goosedesk-supplementary-arrow)');
  assert.equal(await visible.evaluate(e=>getComputedStyle(e).stroke),'rgb(58, 104, 165)');
  await page.locator('#fold-root').click();
  await visible.waitFor({state:'detached'});
  const written=await ws();
  const actual=await full();
  assert.deepEqual(actual.size,sourceSize);
  const bluePixels=await count(actual.png,blue,edgeRegion);
  assert.ok(bluePixels>80,'the solid link must paint blue pixels outside all cards and parent edges');
  assert.ok(await count(actual.png,inkMuted,arrowRegion)>8,'direction arrow must paint pixels near the target-facing edge');
  assert.ok(await count(actual.png,yellow)>20,'the planned parent edge must render in amber');
  const cut=await crop();
  assert.ok(Math.abs(cut.size[0]-edgeRegion[2])<7&&Math.abs(cut.size[1]-edgeRegion[3])<7,JSON.stringify(cut.size));
  assert.ok(await count(cut.png,blue)>70,'cropped bitmap must retain the supplementary curve');
  assert.deepEqual(await ws(),written,'downloads are read-only');

  // Change only the foreign project, keeping the source link and current tree fixed.
  const changed=structuredClone(written);
  changed.projects[1].title='PRIVATE LINKED PROJECT CHANGED';
  changed.projects[1].trees[0].title='PRIVATE TREE CHANGED';
  changed.projects[1].trees[0].nodes.push(node('private-added','outside-root','PRIVATE ADDITION','todo'));
  await put(changed);
  await page.reload();
  const control=await full();
  assert.deepEqual(control.size,actual.size);
  assert.deepEqual(control.png,actual.png,'changing unrelated linked contents must leave the export identical');

  // Compare the same isolated curve across statuses. Doing and done must
  // both be green, but the dashed version must leave actual pixel gaps.
  const paint=async(status,color)=>{
    const state=await ws();
    state.projects[0].trees[0].nodes.find(n=>n.id==='to').status=status;
    await put(state);
    await page.reload();
    const output=await full();
    assert.deepEqual(output.size,sourceSize);
    return count(output.png,color,edgeRegion);
  };
  const done=await paint('done',green);
  const doing=await paint('doing',green);
  const planned=await paint('todo',yellow);
  assert.ok(Math.abs(done-bluePixels)<12,'both static/solid statuses must fill the same curve');
  assert.ok(doing>done*.35&&doing<done*.80,'doing must be green with visible dash gaps');
  assert.ok(planned>done*.35&&planned<done*.80,'planned must be yellow with visible dash gaps');

  // Remove the saved local relation: geometry stays put but the proof pixels vanish.
  const unlinked=await ws();
  unlinked.projects[0].trees[0].links=[];
  await put(unlinked);
  await page.reload();
  const without=await full();
  assert.deepEqual(without.size,actual.size);
  assert.equal(await count(without.png,yellow,edgeRegion),0);
  assert.equal(await count(without.png,inkMuted,arrowRegion),0);
  assert.deepEqual(errors,[]);
  console.log('PASS: exact full PNG size, all four static PNG status strokes, dash gaps, and target arrow pixels, fragment pixels, folded map expanded in export, no foreign linked contents.');
})().catch(e=>{console.error(e);process.exitCode=1;}).finally(async()=>{
  if(browser)await browser.close();
  if(server.exitCode===null&&server.signalCode===null){const end=once(server,'exit');server.kill();await end;}
  rmSync(dir,{recursive:true,force:true});
});

// Run against a disposable GooseDesk server and real WASM build, not personal data.
// Pass GOOSEDESK_TEST_URL pointing at an isolated server started with GOOSEDESK_DB_PATH.
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {chromium,request} = require(process.env.GOOSEDESK_TEST_PLAYWRIGHT || 'playwright');
const url=process.env.GOOSEDESK_TEST_URL;
if (!url) throw Error('Use an isolated GOOSEDESK_TEST_URL');
const title='Велика мапа №1';
const nodes=[{id:'root',parent_id:null,title:'Материнская ветка',kind:'milestone',status:'todo',notes:'',next_step:'',comments:[]}];
for (let i=0;i<15;i++) nodes.push({id:'child'+i,parent_id:'root',title:'Карточка №'+i,kind:'task',
  status:['frozen','doing','todo','done'][i%4],notes:'Заметка '+i,next_step:'',comments:[{id:'com'+i,text:'PRIVATE_CANARY'}]});
const project={id:'qa-export',title:'Экспорт QA',trees:[{id:'tree-qa',title,nodes}]};
async function decoded(page, dl){
  assert.equal(await dl.failure(),null);
  const png=readFileSync(await dl.path());
  assert.equal(png.subarray(0,8).toString('hex'),'89504e470d0a1a0a');
  const width=png.readUInt32BE(16), height=png.readUInt32BE(20);
  assert.ok(width<=8192 && height<=8192 && width*height<=16_000_000);
  const {corner,white,blue}=await page.evaluate(async(bytes)=>{
    const b=await createImageBitmap(new Blob([Uint8Array.from(bytes)],{type:'image/png'}));
    const c=document.createElement('canvas');c.width=b.width;c.height=b.height;
    const d=c.getContext('2d',{willReadFrequently:true});d.drawImage(b,0,0);b.close();
    const pixels=d.getImageData(0,0,c.width,c.height).data;
    let white=0,blue=0;
    for (let i=0;i<pixels.length;i+=4) {
      const [r,g,b]=[pixels[i],pixels[i+1],pixels[i+2]];
      if(r===255&&g===255&&b===255) white++;
      if(r===58&&g===104&&b===165) blue++;
    }
    return {corner:[...pixels.subarray(0,4)],white,blue};
  },[...png]);
  return {width,height,png,corner,white,blue};
}
(async()=>{
  const client=await request.newContext();
  const baseline=await client.get(url+'/api/workspace').then(r=>r.json());
  assert.deepEqual(baseline.projects,[],'the test must not reset a real workspace');
  const seed=await client.put(url+'/api/workspace',{data:{revision:baseline.revision,projects:[project]}});
  assert.equal(seed.status(),200,await seed.text());
  const browser=await chromium.launch({headless:true, ...(process.env.GOOSEDESK_TEST_CHROMIUM ?
    {executablePath:process.env.GOOSEDESK_TEST_CHROMIUM,args:['--no-sandbox','--disable-dev-shm-usage']}:{})});
  try {
    for(const [lang,localized,theme] of [['ru','Экспорт дерева','light'],['uk','Експорт дерева','dark'],['en','Export tree','light']]){
      const page=await browser.newPage({viewport:{width:1000,height:660},acceptDownloads:true});
      const errors=[];page.on('pageerror',e=>errors.push(e.message));
      const exportRequests=[];page.on('request',r=>{if(new URL(r.url()).pathname==='/api/export')exportRequests.push(r.url());});
      await page.addInitScript(({lang,theme})=>{
        localStorage.setItem('goosedesk.lang',lang);localStorage.setItem('goosedesk.theme',theme);
        localStorage.setItem('goosedesk.canvas.7:tree-qa:child0','725,-180');
      },{lang,theme});
      const trigger=page.getByRole('button',{name:localized,exact:true});
      const open=async format=>{await trigger.click();await page.locator('[data-export-format="'+format+'"]').click();};
      const get=async format=>{const [download]=await Promise.all([page.waitForEvent('download'),open(format)]);return download;};
      try {
        await page.goto(url);
        await page.locator('#canvas-node-root').waitFor();
        // Zoom and fold before exporting: only the root is visible in the map.
        await page.locator('#fold-root').click();
        assert.equal(await page.locator('#canvas-node-child0').count(),0);
        const md=await get('markdown');
        assert.ok(md.suggestedFilename().endsWith(' - '+title+'.md'));
        const content=readFileSync(await md.path(),'utf8');
        assert.match(content,/Карточка №14/);assert.match(content,/Заметка 14/);assert.doesNotMatch(content,/PRIVATE_CANARY/);
        assert.equal(exportRequests.length,1);
        assert.equal(new URL(exportRequests[0]).searchParams.get('scope_node_id'),null);
        const full=await decoded(page,await get('png'));
        assert.ok(full.height>660 && full.width>1900,JSON.stringify({width:full.width,height:full.height}));
        assert.deepEqual(full.corner,theme==='light'?[247,247,246,255]:[20,20,20,255]);
        if(theme==='light') assert.ok(full.white>1000&&full.blue>70,'descendant cards, including frozen status, must be present');
        if(lang==='en'){
          await open('region');
          const preview=page.locator('.tree-export-preview');
          await preview.waitFor();
          const canvas=await preview.boundingBox();
          await page.mouse.move(canvas.x+canvas.width*0.12,canvas.y+canvas.height*0.20);
          await page.mouse.down();
          await page.mouse.move(canvas.x+canvas.width*0.62,canvas.y+canvas.height*0.75,{steps:7});
          await page.mouse.up();
          const croppedPromise=page.waitForEvent('download');
          await page.locator('[data-export-format=crop-download]').click();
          const cropped=await decoded(page,await croppedPromise);
          assert.ok(Math.abs(cropped.width/full.width-0.50)<.03 && Math.abs(cropped.height/full.height-.55)<.03);
          assert.notDeepEqual(cropped.png,full.png);
          await open('region');await preview.waitFor();
          await preview.focus();await page.keyboard.press('ArrowRight');await page.keyboard.press('Shift+ArrowDown');
          assert.equal(await page.locator('[data-export-format=crop-download]').isEnabled(),true);
          await page.keyboard.press('Escape');await preview.waitFor({state:'hidden'});
          await page.waitForFunction(()=>document.activeElement?.classList.contains('tree-export-trigger'));
        }
        assert.deepEqual(errors,[]);
      } finally {await page.close();}
    }
    console.log('PASS: real Markdown and PNG downloads across RU/UK/EN, whole folded tree, local themes, saved drag offsets, fragment pixels, keyboard cancel.');
  } finally {await browser.close();await client.dispose();}
})().catch(error=>{console.error(error);process.exitCode=1;});

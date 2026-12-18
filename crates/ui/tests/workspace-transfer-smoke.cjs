// Actual optimized WASM + two disposable Rust/SQLite profiles. Run after building the server
// and UI; environment overrides mirror the other GooseDesk Playwright smoke tests.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const { once } = require('node:events');
const os = require('node:os');
const path = require('node:path');
const { spawn } = require('node:child_process');
const { chromium } = require(process.env.GOOSEDESK_TEST_PLAYWRIGHT || 'playwright');

const root = path.resolve(__dirname, '../../..');
const temp = fs.mkdtempSync(path.join(os.tmpdir(), 'goosedesk-transfer-ui-'));
const web = process.env.GOOSEDESK_TEST_WEB || path.join(root, 'crates', 'ui', 'dist');
const exe = process.env.GOOSEDESK_TEST_EXE || path.join(root, 'target', 'debug',
  process.platform === 'win32' ? 'goosedesk-server.exe' : 'goosedesk-server');
const services = new Set();
const bytes = (name, buffer) => ({name, mimeType: 'application/json', buffer});
const localKey = (tree,node) => `goosedesk.canvas.${tree.length}:${tree}:${node}`;
const batchKey = tree => "goosedesk.canvas-group."+tree.length+":"+tree;
const card = (id,title,parent_id,notes,comments=[]) => ({
  id,parent_id,title,kind:'task',status:'doing',notes,next_step:'Next step',comments
});
const tree = (id,nodes) => ({
  id,title:'Workspace map',nodes
});
const foreign = {
  id:'transfer-p',title:'Львівський проєкт',trees:[tree('transfer-t',[
    card('root','План сайту',null,'Заметка вне облака',[{id:'cm',text:'Private demo comment'}]),
    card('child','Перевірити форму','root','Зв’язана гілка')
  ])]
};
const existing = {
  id:'old-p',title:'Previous workspace',trees:[tree('old-t',[
    card('old','Local card',null,'Local data')
  ])]
};

async function start(name, port = 0) {
  const process = spawn(exe, [], {
    cwd:root,
    env:{...global.process.env,GOOSEDESK_PORT:String(port),GOOSEDESK_WEB_DIR:web,
      GOOSEDESK_DB_PATH:path.join(temp,name+'.sqlite'),GOOSEDESK_SEED_DEMO:'0'},
    stdio:['ignore','pipe','inherit']
  });
  services.add(process);
  let timer;
  try {
    const url = await Promise.race([
      once(process.stdout,'data').then(([chunk])=>String(chunk).match(/http:\/\/127\.0\.0\.1:\d+/)?.[0]),
      new Promise((_,reject)=>{
        timer=setTimeout(()=>reject(Error('Server timeout')),8000);
        process.once('error',reject);
        process.once('exit',code=>reject(Error('Server exited: '+code)));
      })
    ]);
    assert.ok(url);
    return {process,url};
  } finally {
    clearTimeout(timer);
  }
}
async function halt(service) {
  const done = once(service.process,'exit');
  service.process.kill();
  await done;
  services.delete(service.process);
}
const request = (service,url,opts) => fetch(service.url+url,opts);
const state = service => request(service,'/api/workspace').then(r=>r.json());
const backup = service => request(service,'/api/transfer/recovery').then(r=>r.json());
async function replace(service, projects) {
  const response=await request(service,'/api/workspace',{
    method:'PUT',headers:{'Content-Type':'application/json'},
    body:JSON.stringify({revision:(await state(service)).revision,projects})
  });
  assert.equal(response.status,200,await response.text());
}

async function run() {
  const source = await start('source');
  let dest = await start('target');
  await replace(source,[foreign]);
  await replace(dest,[existing]);
  let options={headless:true};
  if(process.env.GOOSEDESK_TEST_CHROMIUM_HELPER){
    const helper=(await import(process.env.GOOSEDESK_TEST_CHROMIUM_HELPER)).default;
    options={...options,executablePath:await helper.executablePath(),args:helper.args};
  } else if(process.env.GOOSEDESK_TEST_CHROMIUM) {
    options={...options,executablePath:process.env.GOOSEDESK_TEST_CHROMIUM,
      args:['--no-sandbox','--disable-dev-shm-usage']};
  }
  const browser=await chromium.launch(options);
  try {
    const context = await browser.newContext({ viewport:{width:1280,height:815},acceptDownloads:true,reducedMotion:'reduce' });
    const page = await context.newPage();
    page.setDefaultTimeout(7000);
    const errors=[];
    page.on('pageerror', e=>errors.push(e.message));
    await page.addInitScript(()=>{ if (!localStorage.getItem('goosedesk.lang')) {
      localStorage.setItem('goosedesk.lang','en'); localStorage.setItem('goosedesk.theme','dark');
    } });
    const open = async url => {
      if (url) await page.goto(url);
      await page.locator('#workspace-transfer-trigger').click();
      await page.getByRole('dialog',{name:'Workspace transfer'}).waitFor();
    };
    const dialog=page.getByRole('dialog',{name:'Workspace transfer'});
    const close = async () => {
      await dialog.getByRole('button',{name:'Close',exact:true}).click();
      await dialog.waitFor({state:'hidden'});
      await page.waitForFunction(()=>document.activeElement.id==='workspace-transfer-trigger');
    };
    await open(source.url);
    await page.evaluate(entry=>{
      for (const [key,value] of Object.entries(entry)) localStorage.setItem(key,value);
    }, {
      [localKey('transfer-t','child')]:'300,-170',
      [batchKey('transfer-t')]:JSON.stringify({offsets:{child:[320,-180]},previous:{child:[300,-170]}}),
      [localKey('transfer-t','invalid')]:'93,81',
      'goosedesk.candidate.native-path':'C:\\do-not-transfer',
      'goosedesk.candidate.token':'example-secret'
    });
    const [outcome,response] = await Promise.all([
      page.waitForEvent('download').catch(error=>error),
      page.waitForResponse(r=>r.url().endsWith('/api/transfer/export')).catch(error=>error),
      dialog.getByRole('button',{name:'Download .goosedesk',exact:true}).click()
    ]);
    assert.ok(!(response instanceof Error),String(response));
    assert.equal(response.status(),200,await response.text());
    assert.ok(!(outcome instanceof Error), `${outcome}
${await dialog.innerText()}
${errors.join(' | ')}`);
    const download=outcome;
    assert.equal(download.suggestedFilename(),'GooseDesk.goosedesk');
    const bundleBytes=fs.readFileSync(await download.path());
    const raw=bundleBytes.toString('utf8');
    const bundle=JSON.parse(raw);
    assert.equal(bundle.version,1);
    assert.equal(bundle.format,'goosedesk-workspace');
    assert.deepEqual(bundle.projects[0].trees[0].nodes.map(n=>n.id),['root','child']);
    assert.deepEqual(bundle.positions,[{tree_id:'transfer-t',node_id:'child',x:320,y:-180}]);
    assert.ok(raw.includes('Private demo comment'));
    for (const value of ['do-not-transfer','example-secret','goosedesk.lang','goosedesk.theme','invalid'])
      assert.ok(!raw.includes(value),value+' must not be exported');
    assert.equal((await backup(source)).available,false);

    await open(dest.url);
    await page.evaluate(entry=>{
      for (const [key,value] of Object.entries(entry)) localStorage.setItem(key,value);
    }, {
      [localKey('old-t','old')]: '-20,80',
      [batchKey('old-t')]:JSON.stringify({offsets:{old:[-44,88]}}),
      [batchKey('transfer-t')]:JSON.stringify({offsets:{child:[91,13]}}),
      [localKey('transfer-t','root')]: '3,4',
      'goosedesk.candidate.native-path':'keep-local-only'
    });
    const old=await state(dest);
    const picker=dialog.locator('input[type=file]');
    const invalid_check = async (file,message) => {
      await picker.setInputFiles(file);
      await dialog.getByRole('alert').filter({hasText:message}).waitFor();
      assert.deepEqual(await state(dest),old);
      assert.equal((await backup(dest)).available,false);
    };
    await invalid_check(bytes('bad.goosedesk',Buffer.from('{"partial":')), 'Could not read');
    await invalid_check(bytes('bad.goosedesk',Buffer.from([0xC3,0x28])), 'Could not read');
    await invalid_check(bytes('huge.goosedesk',Buffer.alloc(8*1024*1024+1)), 'exceeds 8 MiB');
    const choose = async () => {
      await picker.setInputFiles(bytes('Local profile.goosedesk',bundleBytes));
      await dialog.getByRole('heading',{name:'Review before replacing',exact:true}).waitFor();
      await page.waitForFunction(()=>document.activeElement.id==='workspace-transfer-review');
      await dialog.getByText(foreign.title,{exact:true}).waitFor();
      await dialog.getByText(existing.title,{exact:true}).waitFor();
    };
    await choose();
    if(process.env.GOOSEDESK_TEST_SCREENSHOT) await page.screenshot({path:process.env.GOOSEDESK_TEST_SCREENSHOT});
    assert.deepEqual(await state(dest),old);
    assert.equal((await backup(dest)).available,false);
    await dialog.getByRole('button',{name:'Cancel',exact:true}).click();
    assert.deepEqual(await state(dest),old);
    await choose();
    // A concurrent save after preview invalidates the confirm. It must not create a backup
    // or overwrite the newer data/position.
    const edited={...existing,trees:[tree('old-t',[card('old','Local card',null,'Concurrent edit')])]};
    await replace(dest,[edited]);
    const concurrent=await state(dest);
    await dialog.getByRole('button',{name:'Replace workspace',exact:true}).click();
    await dialog.getByRole('alert').filter({hasText:'The workspace changed'}).waitFor();
    assert.deepEqual(await state(dest),concurrent);
    assert.equal((await backup(dest)).available,false);
    assert.equal(await page.evaluate(k=>localStorage.getItem(k),localKey('old-t','old')),'-20,80');

    await dialog.getByRole('button',{name:'Reload workspace',exact:true}).click();
    await dialog.locator('button:not(:disabled)').filter({hasText:'Choose file'}).waitFor();
    await choose();
    await dialog.getByRole('button',{name:'Replace workspace',exact:true}).click();
    await dialog.getByRole('status').filter({hasText:'Workspace imported'}).waitFor();
    const updated=await state(dest);
    assert.deepEqual(updated.projects,bundle.projects);
    assert.equal(updated.revision,concurrent.revision+1);
    assert.equal((await backup(dest)).available,true);
    assert.deepEqual((await backup(dest)).counts.project_names,[existing.title]);
    const snapshot=() => page.evaluate(()=>({...localStorage}));
    const imported=await snapshot();
    assert.equal(imported[localKey('transfer-t','child')],'320,-180');
    assert.equal(imported[localKey('transfer-t','root')],undefined);
    assert.equal(imported[localKey('old-t','old')],undefined);
    assert.equal(await page.evaluate(k=>localStorage.getItem(k),batchKey('transfer-t')),null);
    assert.equal(await page.evaluate(k=>localStorage.getItem(k),batchKey('old-t')),null);
    assert.equal(imported['goosedesk.candidate.native-path'],'keep-local-only');
    await close();

    const samePort=Number(new URL(dest.url).port);
    await halt(dest);
    dest=await start('target',samePort);
    await open(dest.url);
    await dialog.getByRole('button',{name:'Review recovery copy',exact:true}).click();
    await dialog.getByText(existing.title,{exact:true}).waitFor();
    await dialog.getByRole('button',{name:'Cancel',exact:true}).click();
    assert.deepEqual(await state(dest),updated);
    await dialog.getByRole('button',{name:'Review recovery copy',exact:true}).click();
    await dialog.getByRole('button',{name:'Restore recovery copy',exact:true}).click();
    await dialog.getByRole('status').filter({hasText:'Workspace restored'}).waitFor();
    assert.deepEqual((await state(dest)).projects,concurrent.projects);
    assert.deepEqual((await backup(dest)).counts.project_names,[foreign.title]);
    const restored=await snapshot();
    assert.equal(restored[localKey('old-t','old')],'-44,88');
    assert.equal(restored[localKey('transfer-t','child')],undefined);
    assert.equal(restored['goosedesk.candidate.native-path'],'keep-local-only');
    await close();
    for(const [lang,label] of [['ru','Перенос пространства'],['uk','Перенесення простору'],['en','Workspace transfer']]){
      await page.locator('#goosedesk-language-trigger').click();
      await page.locator('#goosedesk-language-'+lang).click();
      await page.getByRole('button',{name:label,exact:true}).click();
      await page.getByRole('dialog',{name:label,exact:true}).waitFor();
      await page.waitForFunction(()=>document.activeElement.id==='workspace-transfer-heading');
      await page.keyboard.press('Escape');
      await page.getByRole('dialog',{name:label,exact:true}).waitFor({state:'hidden'});
    }
    assert.deepEqual(errors,[]);
    console.log('PASS: real .goosedesk file on two profiles; placement-only settings; invalid/oversize/stale and cancel never write; restart + recovery swap; focus and RU/UK/EN.');
  } finally {
    await browser.close();
  }
}
run().catch(error=>{console.error(error);process.exitCode=1;}).finally(async()=>{
  for(const service of services){const stopped=once(service,'exit');service.kill();await stopped;}
  fs.rmSync(temp,{force:true,recursive:true});
});

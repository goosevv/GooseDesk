// Optimized UI against an isolated workspace; the system opener and folder popup
// are observed as a intercepted external URL and a recorded native IPC call.
const assert=require('node:assert/strict');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {mkdtempSync,rmSync}=require('node:fs');
const {tmpdir}=require('node:os');
const {join,resolve}=require('node:path');
const {chromium}=require(process.env.GOOSEDESK_TEST_PLAYWRIGHT||'playwright');
const root=resolve(__dirname,'../../..');
const temp=mkdtempSync(join(tmpdir(),'goosedesk-project-links-'));
const exe=process.env.GOOSEDESK_TEST_EXE||join(root,'target/debug',process.platform==='win32'?'goosedesk-server.exe':'goosedesk-server');
const web=process.env.GOOSEDESK_TEST_WEB||join(root,'crates/ui/dist');
const service=spawn(exe,[],{cwd:root,stdio:['ignore','pipe','inherit'],env:{...process.env,
  GOOSEDESK_PORT:'0',GOOSEDESK_SEED_DEMO:'0',GOOSEDESK_DB_PATH:join(temp,'fixture.sqlite'),GOOSEDESK_WEB_DIR:web}});
const fixture={revision:0,projects:[
  {id:'first',title:'Synthetic A',trees:[{id:'tree-a',title:'Map A',nodes:[]}]},
  {id:'second',title:'Synthetic B',trees:[{id:'tree-b',title:'Map B',nodes:[]}]}
]};
const repo='https://github.com/fictitious-test/example-project';
const phrases={
  ru:['Связи проекта','Репозиторий GitHub','Настроить папку','Сохранить','Открыть на GitHub','Для ИИ','Промпт'],
  uk:['Зв’язки проєкту','Репозиторій GitHub','Налаштувати папку','Зберегти','Відкрити на GitHub','Для ШІ','Промпт'],
  en:['Project links','GitHub repository','Manage folder','Save','Open on GitHub','For AI','Prompt'],
};
let browser;
(async()=>{
  let timer;
  let line;
  try {
    line=String((await Promise.race([once(service.stdout,'data'),new Promise((_,reject)=>{
      timer=setTimeout(()=>reject(Error('Local GooseDesk server did not start')),8000);
      service.once('exit',code=>reject(Error('Local GooseDesk server stopped: '+code)));
    })]))[0]);
  }finally{clearTimeout(timer);}
  const url=line.match(/http:\/\/127\.0\.0\.1:\d+/)?.[0];
  assert.ok(url,line);
  const ws=()=>fetch(url+'/api/workspace').then(r=>r.json());
  const initial=await fetch(url+'/api/workspace',{method:'PUT',headers:{'Content-Type':'application/json'},body:JSON.stringify(fixture)});
  assert.ok(initial.ok,await initial.text());
  const savedWorkspace=await ws();
  let launch={headless:true};
  if(process.env.GOOSEDESK_TEST_CHROMIUM)launch={...launch,executablePath:process.env.GOOSEDESK_TEST_CHROMIUM,args:['--no-sandbox','--disable-dev-shm-usage']};
  browser=await chromium.launch(launch);
  for(const [lang,words] of Object.entries(phrases)){
    const [links,repository,folder,save,open,ai,prompt]=words;
    const context=await browser.newContext({viewport:{width:950,height:730}});
    const outbound=[];
    await context.route('https://github.com/**',route=>{
      outbound.push(route.request().url());
      return route.fulfill({contentType:'text/html',body:'<h1>Mock external browser destination</h1>'});
    });
    const win=lang==='en';
    const base=win?'http://127.0.0.1:4319':url;
    if(win) await context.route(base+'/**',async route=>{
      // Browser-side Windows bridge fixture. Fetch the actual isolated service
      // using its own loopback origin, not the intercepted browser headers.
      assert.equal(route.request().method(),'GET');
      const target=url+route.request().url().slice(base.length);
      const response=await fetch(target);
      return route.fulfill({status:response.status,body:Buffer.from(await response.arrayBuffer()),
        contentType:response.headers.get('content-type')||'application/octet-stream'});
    });
    await context.addInitScript(({lang,win})=>{
      localStorage.setItem('goosedesk.lang',lang);
      localStorage.setItem('goosedesk.theme',win?'dark':'light');
      window.mockCalls=[];
      if(win) window.__TAURI_INTERNALS__={invoke:async(command,payload)=>window.mockCalls.push([command,payload])};
    },{lang,win});
    let page=await context.newPage();
    for(let screen=0;screen<2;screen++){
      page.setDefaultTimeout(6000);
      const errors=[];page.on('pageerror',e=>errors.push(e.message));
      await page.goto(base);
      try { await page.locator('#project-row-second').waitFor(); }
      catch(error){throw Error(`Project fixture did not load (${lang}/${screen}): ${(await page.locator('body').innerText()).slice(0,250)}; ${errors.join(' | ')}`,{cause:error});}
      const dlg=page.getByRole('dialog',{name:links,exact:true});
      const field=dlg.getByRole('textbox',{name:repository,exact:true});
      const saveButton=dlg.getByRole('button',{name:save,exact:true});
      const browserLink=dlg.getByRole('link',{name:open,exact:true});
      const reveal=async id=>{
        await page.locator('#project-row-'+id).press('Shift+F10');
        await page.waitForFunction(()=>document.activeElement.id==='project-menu-0');
        await page.keyboard.press('ArrowDown');
        await page.waitForFunction(()=>document.activeElement.id==='project-menu-links');
        await page.keyboard.press('Enter');
        await dlg.waitFor();
        await page.waitForFunction(()=>document.activeElement?.id==='project-repo-url');
      };
      await reveal('second'); // the nonactive row, where the selected workflow must bind
      assert.equal(await page.locator('.project-heading h1').textContent(),'Synthetic A');
      await dlg.getByText('Synthetic B',{exact:true}).waitFor();
      assert.equal(await dlg.getByRole('button',{name:folder,exact:true}).count(),win?1:0);
      if(!screen){
        assert.equal(await field.inputValue(),'');
        assert.equal(await browserLink.count(),0);
        for(const bad of ['https://user@github.com/fictitious-test/example-project','https://github.com/settings/profile','https://github.com.evil.test/fictitious/repo','https://github.com/fictitious/repo?key=test','https://github.com/fictitious/repo/pulls']){
          await field.fill(bad);
          await saveButton.click();
          await dlg.getByRole('alert').waitFor();
          assert.equal(await field.getAttribute('aria-invalid'),'true');
          assert.equal(await browserLink.count(),0);
        }
        if(win){
          await dlg.getByRole('button',{name:folder,exact:true}).click(); // Folder-only with repo absent.
          await page.waitForFunction(()=>window.mockCalls.length===1);
          assert.deepEqual(await page.evaluate(()=>window.mockCalls),[
            ['project_folder_open_settings',{projectId:'second',lang:'en',dark:true}]
          ]);
          assert.equal(await browserLink.count(),0);
        }
        await field.fill(repo+'.git');
        await saveButton.click();
        await dlg.waitFor({state:'hidden'});
        assert.equal(await page.evaluate(()=>localStorage.getItem('goosedesk.project-github.v1:second')),repo);
        assert.deepEqual(await ws(),savedWorkspace);
        assert.deepEqual(outbound,[]);
        await page.close();
        page=await context.newPage(); // new page on same profile proves durable per-origin storage.
      }else{
        assert.equal(await field.inputValue(),repo);
        assert.equal(await browserLink.getAttribute('rel'),'noopener noreferrer');
        assert.equal(await browserLink.getAttribute('href'),repo);
        const popup=page.waitForEvent('popup');
        await browserLink.click();
        const external=await popup;
        await external.getByText('Mock external browser destination').waitFor();
        assert.deepEqual(outbound,[repo]);
        await external.close();
        await page.keyboard.press('Escape'); // No write.
        await dlg.waitFor({state:'hidden'});
        await reveal('first');
        assert.equal(await field.inputValue(),'');
        assert.equal(await browserLink.count(),0);
        await page.keyboard.press('Escape');
        await dlg.waitFor({state:'hidden'});

        await page.locator('#project-row-second').click();
        await page.getByRole('button',{name:ai,exact:true}).click();
        await page.getByRole('button',{name:prompt,exact:true}).click();
        await page.waitForFunction(()=>!!document.querySelector('pre.exported')?.textContent.trim());
        assert.ok(!(await page.locator('pre.exported').textContent()).includes(repo));
        assert.deepEqual(await ws(),savedWorkspace);

        await reveal('second');
        await field.fill('');
        await saveButton.click();
        await dlg.waitFor({state:'hidden'});
        await reveal('second');
        assert.equal(await field.inputValue(),'');
        assert.equal(await browserLink.count(),0);
        assert.equal(await page.evaluate(()=>localStorage.getItem('goosedesk.project-github.v1:second')),null);
        assert.deepEqual(await ws(),savedWorkspace);
      }
      assert.deepEqual(errors,[]);
    }
    await context.close();
  }
  console.log('PASS: RU/UK/EN, independent GitHub-only and Windows folder controls, per-project persistence, unsafe URL refusal, explicit external open only, editable clear, no export or workspace leakage.');
})().catch(e=>{console.error(e);process.exitCode=1;}).finally(async()=>{
  if(browser)await browser.close();
  if(service.exitCode===null&&service.signalCode===null){const exited=once(service,'exit');service.kill();await exited;}
  rmSync(temp,{recursive:true,force:true});
});

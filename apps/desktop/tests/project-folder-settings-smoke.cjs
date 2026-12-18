// Shipped bundled UI + strict CSP, with mocked native operations. No real file picker.
const {chromium}=require(process.env.GOOSEDESK_TEST_PLAYWRIGHT||'playwright');
const assert=require('node:assert/strict'),fs=require('node:fs'),path=require('node:path');
(async()=>{
  const browser=await chromium.launch({headless:true,
    ...(process.env.GOOSEDESK_TEST_CHROMIUM?{executablePath:process.env.GOOSEDESK_TEST_CHROMIUM}:{}),
    args:['--no-sandbox','--disable-dev-shm-usage']});
  const root=path.join(__dirname,'../codex-review');
  const csp=JSON.parse(fs.readFileSync(path.join(__dirname,'../tauri.conf.json'))).app.security.csp;
  const app='http://tauri.localhost/project-folder-settings.html';
  async function route(page) {
    await page.route('**/*',async route=>{
      const url=new URL(route.request().url());
      const file=url.pathname.slice(1);
      if(url.origin!=='http://tauri.localhost'||!['project-folder-settings.html','project-folder-settings.js',
        'project-folder-settings.css','codex.css','popup-caption.js','popup-caption.css'].includes(file)) return route.abort();
      await route.fulfill({contentType:file.endsWith('.js')?'text/javascript':file.endsWith('.css')?'text/css':'text/html',
        headers:{'Content-Security-Policy':csp},body:fs.readFileSync(path.join(root,file))});
    });
  }
  try {
    const browserOnly=await browser.newPage();await route(browserOnly);await browserOnly.goto(app);
    await browserOnly.getByRole('alert').waitFor();assert.equal(await browserOnly.locator('#project-folder-form').isVisible(),false);
    await browserOnly.close();
    for(const [lang,heading,dark] of [['ru','Локальная папка проекта',true],['uk','Локальна папка проєкту',false],['en','Local project folder',true]]){
      const page=await browser.newPage({viewport:{width:465,height:350}});
      const errors=[]; page.on('pageerror',e=>errors.push(e.message));
      await route(page);
      await page.addInitScript(({lang,dark})=>{
        window.calls=[];window.next='cancel';
        const state={lang,dark,title:'<script>Проект</script>',folder:null,status:'unlinked'};
        window.__TAURI_INTERNALS__={invoke:async(name,args)=>{
          if(name==='codex_popup_caption')return false;
          if(Object.keys(args).length)throw Error('Path or scope entered from page');
          window.calls.push(name);
          if(name==='project_folder_pick'){
            if(window.next==='bad')throw 'unsupported_folder';
            if(window.next!=='cancel'){
              state.folder=window.next==='plain'?'C:\Проєкти\<normal>':'D:\Case Study';
              state.status=window.next==='plain'?'local':'git';
            }
          }else if(name==='project_folder_clear'){state.folder=null;state.status='unlinked';}
          else if(name!=='project_folder_settings')throw Error('Unknown native action');
          return {...state};
        }};
      },{lang,dark});
      await page.goto(app);await page.locator('#project-folder-form').waitFor();
      assert.equal(await page.locator('h1').textContent(),heading);
      assert.equal(await page.locator('.popup-caption-context').textContent(),heading);
      assert.equal(await page.locator('#project-title').textContent(),'<script>Проект</script>');
      assert.equal(await page.locator('#project-title script').count(),0);
      assert.equal(await page.locator('html').evaluate(el=>el.classList.contains('dark')),dark);
      assert.deepEqual(await page.evaluate(()=>window.calls),['project_folder_settings']);
      assert.equal(await page.locator('#unlink-folder').isEnabled(),false);
      await page.locator('#choose-folder').click();
      assert.equal(await page.locator('#folder-status').getAttribute('data-kind'),'unlinked');
      await page.evaluate(()=>window.next='plain');
      await page.locator('#choose-folder').click();
      assert.equal(await page.locator('#folder-status').getAttribute('data-kind'),'local');
      assert.equal(await page.locator('#folder-path').textContent(),'C:\Проєкти\<normal>');
      await page.evaluate(()=>window.next='bad');
      await page.locator('#choose-folder').click();
      await page.getByRole('alert').waitFor();
      assert.equal(await page.locator('#folder-status').getAttribute('data-kind'),'local');
      await page.evaluate(()=>window.next='git');
      await page.locator('#choose-folder').click();
      assert.equal(await page.locator('#folder-status').getAttribute('data-kind'),'git');
      await page.locator('#unlink-folder').click();
      await page.getByRole('dialog').waitFor();
      await page.keyboard.press('Escape');await page.getByRole('dialog').waitFor({state:'hidden'});
      assert.equal((await page.evaluate(()=>window.calls)).includes('project_folder_clear'),false);
      await page.locator('#unlink-folder').click();
      await page.locator('#confirm-unlink').click();
      assert.equal(await page.locator('#folder-status').getAttribute('data-kind'),'unlinked');
      assert.equal(await page.locator('#folder-path').textContent(),'—');
      assert.equal((await page.evaluate(()=>window.calls)).filter(name=>name==='project_folder_clear').length,1);
      assert.deepEqual(errors,[]);
      await page.close();
    }
    console.log('PASS: trusted bundled document, 3 locales, theme, read-only startup, cancel picker, ordinary + Git, bad folder keeps binding, confirmed unlink, no path/scope arguments.');
  }finally{await browser.close();}
})().catch(e=>{console.error(e);process.exitCode=1;});

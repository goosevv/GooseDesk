// Runs the packaged release UI over the real local Rust API and disposable SQLite.
const assert=require('node:assert/strict');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const fs=require('node:fs');
const {tmpdir}=require('node:os');
const {join,resolve}=require('node:path');
const {chromium}=require(process.env.GOOSEDESK_TEST_PLAYWRIGHT||'playwright');
const root=resolve(__dirname,'../../..');
const disposable=fs.mkdtempSync(join(tmpdir(),'goosedesk-project-actions-'));
const exe=process.env.GOOSEDESK_TEST_EXE||join(root,'target/debug',process.platform==='win32'?'goosedesk-server.exe':'goosedesk-server');
const web=process.env.GOOSEDESK_TEST_WEB;
const child=spawn(exe,[],{cwd:root,env:{...process.env,GOOSEDESK_PORT:'0',GOOSEDESK_DB_PATH:join(disposable,'project-actions.sqlite'),...(web?{GOOSEDESK_WEB_DIR:web}:{}),GOOSEDESK_SEED_DEMO:'1'},stdio:['ignore','pipe','inherit']});
const started=new Promise((resolve,reject)=>{
  const t=setTimeout(()=>reject(Error('Server did not start')),5000);
  child.stdout.on('data',b=>{const url=b.toString().match(/http:\/\/127\.0\.0\.1:\d+/);if(url){clearTimeout(t);resolve(url[0]);}});
  child.once('error',reject);
});
(async()=>{
  const url=await started, options={};
  if(process.env.GOOSEDESK_TEST_CHROMIUM_HELPER){
    const helper=(await import(process.env.GOOSEDESK_TEST_CHROMIUM_HELPER)).default;
    Object.assign(options,{executablePath:await helper.executablePath(),args:helper.args});
  }
  const browser=await chromium.launch(options);
  try {
    const page=await browser.newPage({viewport:{width:1100,height:700}});
    page.setDefaultTimeout(8000);
    const errors=[];
    page.on('pageerror',e=>errors.push(String(e)));
    const W=async()=>await page.request.get(url+'/api/workspace').then(r=>r.json());
    const first='demo-launch', second='demo-book-club';
    const row=id=>page.locator('#project-row-'+id);
    const heading=title=>page.getByRole('heading',{name:title,exact:true});
    const role=(name)=>page.getByRole('dialog',{name,exact:true});
    const named=(scope,name)=>scope.getByRole('button',{name,exact:true});
    const menu=()=>page.getByRole('menu',{name:'Действия с проектом'});
    const open=async(id,via='mouse')=>{
      if(via==='keyboard')await row(id).press('Shift+F10');
      else await row(id).click({button:'right'});
      await menu().waitFor();
      await page.waitForFunction(()=>document.activeElement?.id==='project-menu-0');
      assert.equal(await row(id).getAttribute('aria-expanded'),'true');
    };

    await page.goto(url);
    await heading('Запуск сайта').waitFor();
    const clean=await W();
    assert.equal(await page.locator('.sidebar-subtitle').count(),0);
    assert.equal(await page.locator('.caption-brand').isVisible(),true);
    assert.equal(await page.locator('.appbar-wordmark').isVisible(),false);
    const brand=await page.locator('.caption-brand').boundingBox();
    const search=await page.locator('.search-trigger').boundingBox();
    assert.ok(search.y-(brand.y+brand.height)<22,"No empty subtitle slot below the brand");
    await named(page,'Скрыть боковую панель').click();
    assert.equal(await page.locator('.appbar-wordmark').isVisible(),true);
    await named(page,'Показать боковую панель').click();
    assert.equal(await page.locator('.appbar-wordmark').isVisible(),false);
    await page.locator('#canvas-node-demo-landing').click();
    const layoutEntry='goosedesk.canvas.16:demo-launch-plan:demo-landing';
    await page.evaluate(key=>localStorage.setItem(key,"15,8"),layoutEntry);
    await open(second,'keyboard');
    await page.keyboard.press('Escape');
    await menu().waitFor({state:'hidden'});
    await page.waitForFunction(id=>document.activeElement?.id==='project-row-'+id,second);
    assert.deepEqual(await W(),clean);
    await row(second).press('Shift+F10');
    await page.keyboard.press('Escape'); // Escape before animation-frame autofocus also closes it.
    await menu().waitFor({state:'hidden'});
    await open(second);
    await page.mouse.click(620,90);
    await menu().waitFor({state:'hidden'});

    await open(second);
    await menu().getByRole('menuitem',{name:'Переименовать проект',exact:true}).click();
    const rename=role('Переименовать проект'), input=rename.getByRole('textbox',{name:'Название',exact:true});
    await input.waitFor();
    assert.equal(await input.inputValue(),'Клуб читателей');
    await input.fill('  ');
    await named(rename,'Сохранить').click();
    await rename.getByRole('alert').filter({hasText:'от 1 до 160'}).waitFor();
    await input.fill('я'.repeat(161));
    await named(rename,'Сохранить').click();
    await rename.getByRole('alert').waitFor();
    assert.deepEqual(await W(),clean);
    // Duplicate names are permitted, but actions still target the chosen stable ID.
    await input.fill('  Запуск сайта  ');
    await input.press('Enter');
    await rename.waitFor({state:'hidden'});
    const renamed=await W();
    assert.equal(renamed.revision,clean.revision+1);
    assert.equal(renamed.projects[1].id,second);
    assert.equal(renamed.projects[1].title,'Запуск сайта');
    assert.deepEqual(renamed.projects[1].trees,clean.projects[1].trees);
    assert.deepEqual(renamed.projects[0],clean.projects[0]);
    await page.waitForFunction(id=>document.activeElement?.id==='project-row-'+id,second);
    assert.equal(await row(first).getAttribute('aria-current'),'page');

    await open(second,'keyboard');
    await page.keyboard.press('End');
    await page.waitForFunction(()=>document.activeElement?.id==='project-menu-1');
    await page.keyboard.press('Enter');
    const remove=role('Удалить проект');
    await remove.waitFor();
    await remove.getByText('Запуск сайта',{exact:true}).waitFor();
    assert.match(await remove.locator('.project-action-meta').textContent(),/Деревьев1Карточек1Из них задач1/);
    await page.waitForFunction(()=>document.activeElement?.textContent.trim()==='Отмена');
    await page.keyboard.press('Tab');
    await page.waitForFunction(()=>document.activeElement?.textContent.trim()==='Удалить');
    await page.keyboard.press('Tab');
    await page.waitForFunction(()=>document.activeElement?.textContent.trim()==='Отмена');
    await named(remove,'Отмена').click();
    assert.deepEqual(await W(),renamed);

    await open(second);
    await menu().getByRole('menuitem',{name:'Удалить проект',exact:true}).click();
    await named(remove,'Удалить').click();
    await row(second).waitFor({state:'hidden'});
    const removedSecond=await W();
    assert.equal(removedSecond.revision,renamed.revision+1);
    assert.deepEqual(removedSecond.projects,[clean.projects[0]]);
    await page.locator('#canvas-node-demo-landing.selected').waitFor();
    assert.equal(await page.evaluate(key=>localStorage.getItem(key),layoutEntry), '15,8');
    await named(page,'Отменить действие').click();
    await row(second).waitFor();
    assert.deepEqual((await W()).projects,renamed.projects);

    await page.locator('#canvas-node-demo-landing').click();
    await named(page,'Для ИИ').click();
    await named(page,'Markdown').click();
    await page.waitForFunction(()=>document.querySelector('.exported')?.textContent.includes('Собрать лендинг'));
    await open(first);
    await menu().getByRole('menuitem',{name:'Удалить проект',exact:true}).click();
    assert.match(await remove.locator('.project-action-meta').textContent(),/Деревьев1Карточек4Из них задач3/);
    await named(remove,'Удалить').click();
    await row(first).waitFor({state:'hidden'});
    await page.waitForFunction(()=>document.querySelector('.exported')?.textContent.includes('Выбрать книгу'));
    await page.locator('#canvas-node-demo-book').waitFor();
    assert.equal(await row(second).getAttribute('aria-current'),'page');
    assert.equal(await page.locator('#canvas-node-demo-landing').count(),0);
    await page.waitForFunction(id=>document.activeElement?.id==='project-row-'+id,second);

    await open(second);
    await menu().getByRole('menuitem',{name:'Удалить проект',exact:true}).click();
    await named(remove,'Удалить').click();
    await page.locator('.empty-new-project').waitFor();
    await page.waitForFunction(()=>document.activeElement?.classList.contains('empty-new-project'));
    assert.deepEqual((await W()).projects,[]);
    await page.reload();
    await page.locator('.empty-new-project').waitFor();
    assert.deepEqual((await W()).projects,[]);
    await page.locator('.empty-new-project').click();
    const add=role('Новый проект');
    await add.getByRole('textbox',{name:'Название'}).fill('Новый после удаления');
    await named(add,'Сохранить').click();
    await heading('Новый после удаления').waitFor();

    // Both themes, keyboard locales and stale tabs cannot remove a newer project.
    const newId=(await W()).projects[0].id;
    await named(page,'Переключить тему').click();
    assert.equal(await page.locator('.desk').getAttribute('data-theme'),'dark');
    for(const [language,option,menuName,item] of [
      ['Язык','UK Українська','Дії з проєктом','Видалити проєкт'],
      ['Мова','EN English','Project actions','Delete project'],
      ['Language','RU Русский','Действия с проектом','Удалить проект'],
    ]){
      await named(page,language).click();
      await page.getByRole('menuitemradio',{name:option}).click();
      assert.equal(await page.getByText(/Личное пространство|Особистий простір|Personal workspace/).count(),0);
      await row(newId).press('Shift+F10');
      await page.getByRole('menu',{name:menuName,exact:true}).getByRole('menuitem',{name:item,exact:true}).waitFor();
      await page.keyboard.press('Escape');
      await page.locator('.project-menu-layer').waitFor({state:'hidden'});
    }
    await open(newId);
    await menu().getByRole('menuitem',{name:'Удалить проект',exact:true}).click();
    const latest=await W();
    latest.projects[0].title='Из другой вкладки';
    assert.equal((await page.request.put(url+'/api/workspace',{data:latest})).status(),200);
    await named(remove,'Удалить').click();
    await page.getByRole('alert').filter({hasText:'Данные изменились'}).waitFor();
    assert.equal((await W()).projects[0].title,'Из другой вкладки');
    await named(remove,'Отмена').click();
    await page.reload();
    await heading('Из другой вкладки').waitFor();

    // Verify the actual dark menu sits above the rail and remains within viewport
    // when opened near the bottom/right edge at the compact native dimensions.
    await page.setViewportSize({width:720,height:500});
    await row(newId).evaluate(button=>button.dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,clientX:719,clientY:499})));
    const box=await menu().boundingBox();
    assert.ok(box.x>=0&&box.y>=0&&box.x+box.width<=720&&box.y+box.height<=500,JSON.stringify(box));
    assert.deepEqual(errors,[]);
    console.log('PASS mouse/Shift+F10, trim/limits, exact confirmation, focus, cancel, stale save fencing, stable IDs, Undo, no ghost selection, empty/restart, RU/UK/EN and both themes');
  } finally {
    await browser.close();
  }
})().catch(e=>{console.error(e);process.exitCode=1;}).finally(async()=>{
  if(child.exitCode===null&&child.pid){child.kill();await once(child,'exit');}
  fs.rmSync(disposable,{recursive:true,force:true});
});

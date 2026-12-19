// Actual browser entry point with disposable SQLite and browser profile.
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {tmpdir}=require('node:os');
const {resolve,join}=require('node:path');
const {chromium}=require(process.env.GOOSEDESK_TEST_PLAYWRIGHT||'playwright');
const root=resolve(__dirname,'../../..');
const temp=fs.mkdtempSync(join(tmpdir(),'goosedesk-branch-list-'));
const service=spawn(process.env.GOOSEDESK_TEST_EXE||join(root,'target/debug',process.platform==='win32'?'goosedesk-server.exe':'goosedesk-server'),[], {
    cwd:root,env:{...process.env,GOOSEDESK_PORT:'0',GOOSEDESK_SEED_DEMO:'0',GOOSEDESK_WEB_DIR:process.env.GOOSEDESK_TEST_WEB||join(root,'crates/ui/dist'),GOOSEDESK_DB_PATH:join(temp,'test.sqlite')},
    stdio:['ignore','pipe','inherit'],
});
const n=(id,title,parent_id=null)=>({id,title,parent_id,kind:'task',status:'doing'});
const original=[n('root','Review'),n('old','Keep original','root'),n('neighbor','Leave in place'),n('other-child','Unrelated child','neighbor')];
const links=[{id:'edge',source_id:'neighbor',target_id:'old'}];
const text='- [x] Сборка\n  - Перевірити 🌿\n- Publish';
const labels={ru:['Ветка из списка','Отменить действие','Карта изменилась'],uk:['Гілка зі списку','Скасувати дію','Карта змінилася'],en:['Branch from list','Undo','The map changed']};
let browser;
(async()=>{
    const url=String((await once(service.stdout,'data'))[0]).match(/http:\/\/127\.0\.0\.1:\d+/)?.[0];
    assert.ok(url);
    const ws=()=>fetch(url+'/api/workspace').then(r=>r.json());
    const put=async(state)=>{
        const r=await fetch(url+'/api/workspace',{method:'PUT',headers:{'Content-Type':'application/json'},body:JSON.stringify(state)});
        assert.ok(r.ok,await r.text());
    };
    await put({revision:0,projects:[{id:'p',title:'Sample',trees:[{id:'t',title:'Main',nodes:original,links}]}]});
    let launch={headless:true};
    if(process.env.GOOSEDESK_TEST_CHROMIUM_HELPER){
        const helper=(await import(process.env.GOOSEDESK_TEST_CHROMIUM_HELPER)).default;
        launch={...launch,executablePath:await helper.executablePath(),args:helper.args};
    } else if(process.env.GOOSEDESK_TEST_CHROMIUM){
        launch={...launch,executablePath:process.env.GOOSEDESK_TEST_CHROMIUM,args:['--no-sandbox','--disable-dev-shm-usage']};
    }
    browser=await chromium.launch(launch);
    const tree=w=>w.projects[0].trees[0];
    for (const [lang,[title,undoLabel,staleLabel]] of Object.entries(labels)){
        const page=await browser.newPage({viewport:{width:1100,height:780}});
        const errors=[]; page.on('pageerror',e=>errors.push(e.message));
        page.setDefaultTimeout(8000);
        await page.addInitScript(lang=>{
            localStorage.setItem('goosedesk.lang',lang);
            if (!sessionStorage.getItem('initialized')) {
                localStorage.setItem('goosedesk.canvas.1:t:neighbor','0,28');
                sessionStorage.setItem('initialized','1');
            }
        },lang);
        await page.goto(url);
        await page.locator('.map-grid.canvas-ready').waitFor();
        const source=page.locator('#canvas-node-root');
        const modal=page.getByRole('dialog',{name:title,exact:true});
        const launch=async()=>{
            if(lang==='uk') await source.press('Shift+F10');
            else await source.click({button:'right'});
            await page.getByRole('menuitem',{name:title,exact:true}).click();
            await modal.waitFor();
            await page.waitForFunction(()=>document.activeElement?.id==='branch-list-input');
        };
        const field=page.locator('#branch-list-input');
        const submit=page.locator('#branch-list-insert');
        const preview=()=>modal.locator('.branch-list-items li').evaluateAll(rows=>rows.map(row=>[Number(row.dataset.depth),row.textContent]));
        const positions=()=>page.evaluate(()=>['root','old','neighbor'].map(id=>{
            const el=document.getElementById('canvas-node-'+id);
            return [el.style.left,el.style.top];
        }));
        const start=await ws();
        const stablePositions=await positions();
        await launch();
        if(lang==='ru') {
            await page.keyboard.type('native edit');
            await page.keyboard.press('Control+z');
            const nativeEdit=await field.inputValue();
            assert.ok('native edit'.startsWith(nativeEdit)&&nativeEdit.length<'native edit'.length,'native textarea edits retain Chromium undo');
            const cancel=page.locator('#branch-list-cancel');
            assert.equal(await cancel.evaluate(el=>el.dispatchEvent(new KeyboardEvent('keydown',{key:'z',code:'KeyZ',ctrlKey:true,bubbles:true,cancelable:true}))),true,'editing dialog blocks app Undo even outside its text box');
            await field.fill('Keep my unfinished branch');
            await page.mouse.click(10,10);
            assert.ok(await modal.isVisible());
            assert.equal(await field.inputValue(),'Keep my unfinished branch');
            assert.deepEqual(await ws(),start);
        }
        await field.fill('- Build\n   Test\n  Release');
        assert.equal(await submit.isDisabled(),true);
        await field.fill(text);
        await modal.locator('li[data-depth="1"]').waitFor();
        assert.deepEqual(await preview(),[[0,'Сборка'],[1,'Перевірити 🌿'],[0,'Publish']]);
        await page.keyboard.press('Escape');
        await modal.waitFor({state:'hidden'});
        await page.waitForFunction(()=>document.activeElement?.id==='canvas-node-root');
        assert.deepEqual(await ws(),start);

        await launch();
        await field.fill(text);
        if(lang==='en') {
            const newer=await ws();
            tree(newer).nodes[0].title='Updated Review';
            await put(newer);
            const beforeRetry=await ws();
            await submit.click();
            await modal.getByRole('alert').filter({hasText:staleLabel}).waitFor();
            assert.deepEqual(await ws(),beforeRetry);
            await modal.getByRole('button',{name:'Reload workspace',exact:true}).click();
            await modal.getByText('Updated Review',{exact:true}).waitFor();
            assert.deepEqual(await preview(),[[0,'Сборка'],[1,'Перевірити 🌿'],[0,'Publish']]);
        }
        const beforeCommit=await ws();
        await submit.click();
        await modal.waitFor({state:'hidden'});
        const inserted=await ws(), map=tree(inserted);
        assert.equal(inserted.revision,beforeCommit.revision+1);
        assert.deepEqual(map.links,links);
        assert.deepEqual(map.nodes.slice(0,original.length),tree(beforeCommit).nodes);
        const [build,test,publish]=map.nodes.slice(original.length);
        assert.deepEqual([build.parent_id,test.parent_id,publish.parent_id],[original[0].id,build.id,original[0].id]);
        assert.deepEqual([build.status,test.status,publish.status],['todo','todo','todo']);
        await page.locator('#canvas-node-'+test.id).waitFor();
        assert.deepEqual(await positions(),stablePositions);
        await page.reload();
        await page.locator('.map-grid.canvas-ready').waitFor();
        await page.locator('#canvas-node-'+test.id).waitFor();
        assert.deepEqual(await positions(),stablePositions);
        const action=page.getByRole('button',{name:undoLabel,exact:true});
        await page.waitForFunction(()=>document.querySelector('[aria-keyshortcuts="Control+Z Meta+Z"]:not(:disabled)'));
        if(lang==='ru') {
            await source.focus();
            await page.keyboard.press('Control+z');
        } else await action.click();
        await page.locator('#canvas-node-'+test.id).waitFor({state:'detached'});
        assert.deepEqual(tree(await ws()),tree(beforeCommit));
        assert.deepEqual(await positions(),stablePositions);
        assert.deepEqual(errors,[]);
        await page.close();
    }

    const folds=await browser.newPage({viewport:{width:1100,height:780}});
    await folds.addInitScript(()=>localStorage.setItem('goosedesk.lang','en'));
    await folds.goto(url);
    await folds.locator('.map-grid.canvas-ready').waitFor();
    const rootFold=folds.locator('#fold-root');
    const otherFold=folds.locator('#fold-neighbor');
    const foldedBefore=await ws();
    await rootFold.click();
    await folds.locator('#canvas-node-old').waitFor({state:'detached'});
    await folds.locator('.map-grid.canvas-ready').waitFor();
    await folds.locator('#canvas-node-root').click({button:'right'});
    await folds.getByRole('menuitem',{name:'Branch from list',exact:true}).click();
    await folds.locator('#branch-list-input').fill('One more card');
    await folds.locator('#branch-list-insert').click();
    await folds.locator('#canvas-node-old').waitFor();
    assert.equal(await rootFold.getAttribute('aria-expanded'),'true');
    await otherFold.click();
    await folds.locator('#canvas-node-other-child').waitFor({state:'detached'});
    await folds.getByRole('button',{name:'Undo',exact:true}).click();
    await folds.locator('#canvas-node-old').waitFor({state:'detached'});
    assert.equal(await rootFold.getAttribute('aria-expanded'),'false');
    assert.equal(await otherFold.getAttribute('aria-expanded'),'false');
    assert.deepEqual(tree(await ws()),tree(foldedBefore));
    await folds.close();
    console.log('branch-list smoke passed in Russian, Ukrainian and English; no writes on cancel, validation and stale revision; durable insertion, unchanged links/positions and recipe Undo restoring only the original auto-unfold');
})().catch(e=>{console.error(e);process.exitCode=1}).finally(async()=>{await browser?.close();service.kill();fs.rmSync(temp,{recursive:true,force:true});});

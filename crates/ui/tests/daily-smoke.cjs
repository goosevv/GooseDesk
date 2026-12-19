// Cross-project work queue and quick child UI smoke, on an isolated local database.
const assert = require('node:assert/strict');
const {spawn} = require('node:child_process');
const {once} = require('node:events');
const {mkdirSync,mkdtempSync,rmSync} = require('node:fs');
const {tmpdir} = require('node:os');
const {dirname,join,resolve} = require('node:path');
const {chromium} = require(process.env.GOOSEDESK_TEST_PLAYWRIGHT || 'playwright');

const root = resolve(__dirname,'../../..');
const home = mkdtempSync(join(tmpdir(),'goosedesk-daily-'));
const exe = process.env.GOOSEDESK_TEST_EXE || join(root,'target/debug',process.platform==='win32'?'goosedesk-server.exe':'goosedesk-server');
const dist = process.env.GOOSEDESK_TEST_WEB || join(root,'crates/ui/dist');
const server=spawn(exe,[],{cwd:root,env:{...process.env,GOOSEDESK_PORT:'0',GOOSEDESK_SEED_DEMO:'0',GOOSEDESK_DB_PATH:join(home,'daily.sqlite'),GOOSEDESK_WEB_DIR:dist},stdio:['ignore','pipe','inherit']});

(async()=>{
    let timer;
    let line;
    try {
        line=String((await Promise.race([once(server.stdout,'data'),new Promise((_,reject)=>{
            timer=setTimeout(()=>reject(Error('Local test server did not start')),5000);
            server.once('error',reject); server.once('exit',code=>reject(Error('Local test server stopped: '+code)));
        })]))[0]);
    } finally {clearTimeout(timer);}
    const url=line.match(/http:\/\/127\.0\.0\.1:\d+/)?.[0];
    assert.ok(url,'Missing loopback URL: '+line);
    let launch={headless:true};
    if(process.env.GOOSEDESK_TEST_CHROMIUM_HELPER){
        const helper=(await import(process.env.GOOSEDESK_TEST_CHROMIUM_HELPER)).default;
        launch={...launch,executablePath:await helper.executablePath(),args:helper.args};
    } else if (process.env.GOOSEDESK_TEST_CHROMIUM) {
        launch={...launch,executablePath:process.env.GOOSEDESK_TEST_CHROMIUM,args:['--no-sandbox','--disable-dev-shm-usage']};
    }
    const browser=await chromium.launch(launch);
    try {
        const page=await browser.newPage({viewport:{width:1366,height:864}});
        page.setDefaultTimeout(5000);
        const errors=[];
        page.on('pageerror',e=>errors.push(String(e)));
        const n=(id,parent_id,title,status='todo',next_step='')=>({id,parent_id,title,status,next_step,kind:'task',notes:'',comments:[]});
        const p=(id,title,treeId,treeTitle,nodes,links=[])=>({id,title,trees:[{id:treeId,title:treeTitle,nodes,links}]});
        const edge=(id,source_id,target_id)=>({id,source_id,target_id});
        const projects=[
            p('tv','GooseTV','tv-map','QA Release',[
                n('tv-root',null,'Samsung'),
                n('tv-layer','tv-root','Playback'),
                n('tv-det','tv-layer','Resume test','doing','Return from Home, then check position'),
                n('tv-hold','tv-root','Existing later test','todo','Later'),
                n('tv-done','tv-det','Finished bug','done','Keep out'),
                n('tv-frozen','tv-det','Deferred case','frozen','Keep out'),
                n('tv-from','tv-root','Incoming case')
            ],[edge('incoming-manual','tv-from','tv-det')]),
            p('office','Office','office-map','Planning',[
                n('office-root',null,'Backlog'),
                n('office-active','office-root','Resume test','doing',''),
                n('office-run','office-root','Run regression','doing',''),
                n('office-first','office-run','First browser check'),
                n('office-extra','office-root','Extra browser check'),
                n('office-inbound','office-root','Document launch','doing','Legacy fallback')
            ],[
                edge('related-regression','office-run','office-extra'),
                edge('incoming-office','office-extra','office-active'),
                edge('related-only','office-inbound','office-extra')
            ])
        ];
        const response=await page.request.put(url+'/api/workspace',{data:{revision:0,projects}});
        assert.ok(response.ok(),await response.text());
        const workspace=()=>page.request.get(url+'/api/workspace').then(r=>r.json());
        const snapshot=()=>workspace().then(w=>w.projects[0].trees[0].nodes);
        const revision=()=>workspace().then(w=>w.revision);
        await page.goto(url);
        await page.getByRole('heading',{name:'GooseTV',exact:true}).waitFor();
        await page.locator('#fold-tv-root').click();
        await page.locator('#canvas-node-tv-det').waitFor({state:'detached'});
        const queue=page.getByRole('button',{name:'В работе',exact:true});
        await queue.press('Enter');
        let dialog=page.getByRole('dialog',{name:'В работе',exact:true});
        await dialog.waitFor();
        assert.equal(await dialog.locator('.daily-row').count(),4);
        assert.deepEqual(await dialog.locator('.daily-source strong').allTextContents(),
            ['Resume test','Run regression','Document launch','Resume test']);
        assert.equal(await dialog.locator('button button').count(),0);
        const tvManual=dialog.locator('.daily-row').filter({hasText:'GooseTV'});
        assert.equal(await tvManual.getByRole('button').count(),1);
        assert.equal(await tvManual.locator('button.daily-next').count(),0);
        const plan=dialog.locator('.daily-row').filter({hasText:'Run regression'});
        await plan.getByRole('button',{name:'Следующий шаг: First browser check',exact:true}).waitFor();
        assert.equal(await plan.getByText('Extra browser check',{exact:true}).count(),0);
        await dialog.getByRole('button',{name:'Следующий шаг: Extra browser check',exact:true}).waitFor();
        assert.equal(await dialog.getByText('Legacy fallback',{exact:true}).count(),0);
        await dialog.getByText('GooseTV › QA Release › Samsung › Playback',{exact:true}).waitFor();
        await dialog.getByText('Следующий шаг: Return from Home, then check position',{exact:true}).waitFor();
        await dialog.getByText('Следующий шаг не задан',{exact:true}).waitFor();
        assert.equal(await dialog.getByText('Finished bug',{exact:true}).count(),0);
        assert.equal(await dialog.getByText('Existing later test',{exact:true}).count(),0);
        assert.match(await dialog.locator('.daily-row').first().textContent(),/Return from Home/);
        await dialog.getByRole('button',{name:/GooseTV.*QA Release.*Samsung.*Playback.*Resume test/}).press('Enter');
        await dialog.waitFor({state:'hidden'});
        await page.locator('#canvas-node-tv-det.selected').waitFor();
        await page.getByRole('heading',{name:'Resume test',exact:true}).waitFor();
        await queue.click();
        dialog=page.getByRole('dialog',{name:'В работе',exact:true});
        await dialog.getByRole('button',{name:/Office.*Planning.*Backlog.*Resume test/}).click();
        await page.getByRole('heading',{name:'Office',exact:true}).waitFor();
        await page.locator('#canvas-node-office-active.selected').waitFor();
        console.log('cross-project / same title / no planned or finished / deep folded route / mouse and keyboard');

        // Jump to a folded direct child in the current tree by keyboard.
        const runFold=page.locator('#fold-office-run');
        await runFold.click();
        await page.locator('#canvas-node-office-first').waitFor({state:'detached'});
        await queue.click();
        dialog=page.getByRole('dialog',{name:'В работе',exact:true});
        const sourceButton=dialog.getByRole('button',{name:/Office.*Planning.*Backlog.*Run regression/});
        // Opening the dialog schedules initial focus on the next animation frame.
        // Wait for it before tabbing so the opening callback cannot steal test focus.
        const focused=page.locator(':focus');
        await dialog.locator('.daily-close').and(focused).waitFor();
        await page.keyboard.press('Tab');
        await dialog.locator('.daily-source').first().and(focused).waitFor();
        await page.keyboard.press('Tab');
        await sourceButton.and(focused).waitFor();
        await page.keyboard.press('Tab');
        const direct=dialog.getByRole('button',{name:'Следующий шаг: First browser check',exact:true});
        await direct.and(focused).waitFor();
        await page.keyboard.press('Enter');
        await dialog.waitFor({state:'hidden'});
        await page.locator('#canvas-node-office-first.selected').waitFor();
        assert.equal(await runFold.getAttribute('aria-expanded'),'true');
        await page.waitForFunction(()=>document.activeElement.id==='canvas-node-office-first');
        // A row itself still opens the source, and the inspector reports the same step.
        await queue.click();
        await sourceButton.click();
        await page.locator('#canvas-node-office-run.selected').waitFor();
        const nextInInspector=page.getByRole('button',{name:'First browser check',exact:true});
        await nextInInspector.waitFor();

        // The outgoing-link-only row can jump from a different project.
        await page.getByRole('button',{name:/GooseTV/}).click();
        await queue.click();
        await dialog.getByRole('button',{name:'Следующий шаг: Extra browser check',exact:true}).click();
        await dialog.waitFor({state:'hidden'});
        await page.getByRole('heading',{name:'Office',exact:true}).waitFor();
        await page.locator('#canvas-node-office-extra.selected').waitFor();
        console.log('linked title / rank / folded child and selected tree / Tab + Enter / inspector parity / cross-project outgoing link');

        // Quick child: cancellation does not write, and a folded branch expands only on success.
        await page.getByRole('button',{name:/GooseTV/}).click();
        const fold=page.locator('#fold-tv-root');
        await fold.waitFor();
        if((await fold.getAttribute('aria-expanded'))==='true')await fold.click();
        await page.locator('#canvas-node-tv-root').click();
        const create=page.getByRole('button',{name:'Добавить подзадачу',exact:true});
        const original=await revision();
        await create.press('Enter');
        let quick=page.getByRole('dialog',{name:'Добавить подзадачу',exact:true});
        let input=quick.getByRole('textbox',{name:'Название',exact:true});
        await input.fill('Ignore this draft');
        await input.press('Escape');
        await quick.waitFor({state:'hidden'});
        assert.equal(await revision(),original);
        assert.equal((await snapshot()).find(n=>n.title==='Ignore this draft'),undefined);
        await page.waitForFunction(()=>document.activeElement.matches('.quick-child-trigger'));
        await create.click();
        quick=page.getByRole('dialog',{name:'Добавить подзадачу',exact:true});
        input=quick.getByRole('textbox',{name:'Название',exact:true});
        assert.equal(await quick.getByRole('textbox').count(),1);
        await input.fill('  Проверить ручную паузу  ');
        await input.press('Enter');
        await quick.waitFor({state:'hidden'});
        assert.equal(await revision(),original+1);
        const added=(await snapshot()).find(n=>n.title==='Проверить ручную паузу');
        assert.ok(added);
        assert.equal(added.parent_id,'tv-root');
        assert.equal(added.kind,'task');
        assert.equal(added.status,'todo');
        await page.locator('#canvas-node-'+added.id+'.selected').waitFor();
        assert.equal(await fold.getAttribute('aria-expanded'),'true');
        await page.getByRole('button',{name:'Отменить действие',exact:true}).click();
        await page.locator('#canvas-node-'+added.id).waitFor({state:'detached'});
        assert.equal((await snapshot()).find(n=>n.id===added.id),undefined);
        await page.getByRole('button',{name:'Новая ветка',exact:true}).click();
        const full=page.getByRole('dialog',{name:'Новая ветка',exact:true});
        await full.getByRole('combobox',{name:'Тип',exact:true}).waitFor();
        await full.getByRole('textbox',{name:'Название',exact:true}).press('Escape');
        await full.waitFor({state:'hidden'});
        console.log('single input / Esc with identical revision+focus / Enter / parent expands / defaults / Undo / full edit');

        await page.getByRole('button',{name:'Переключить тему',exact:true}).click();
        assert.equal(await page.locator('.desk').getAttribute('data-theme'),'dark');
        await page.getByRole('button',{name:'Язык',exact:true}).click();
        await page.getByRole('menuitemradio',{name:/Українська/}).click();
        await page.getByRole('button',{name:'У роботі',exact:true}).click();
        const ukQueue=page.getByRole('dialog',{name:'У роботі',exact:true});
        await ukQueue.getByText('Наступний крок: Return from Home, then check position',{exact:true}).waitFor();
        await ukQueue.getByRole('button').first().press('Escape');
        await ukQueue.waitFor({state:'hidden'});
        await page.getByRole('button',{name:'Мова',exact:true}).click();
        await page.getByRole('menuitemradio',{name:/English/}).click();
        await page.getByRole('button',{name:'In progress',exact:true}).click();
        const enQueue=page.getByRole('dialog',{name:'In progress',exact:true});
        await enQueue.getByText('No next step',{exact:true}).waitFor();
        await enQueue.getByRole('button').first().press('Escape');
        await enQueue.waitFor({state:'hidden'});
        await page.locator('#canvas-node-tv-root').click();
        await page.getByRole('button',{name:'Add subtask',exact:true}).click();
        const enQuick=page.getByRole('dialog',{name:'Add subtask',exact:true});
        await enQuick.getByRole('textbox',{name:'Title',exact:true}).press('Escape');
        await enQuick.waitFor({state:'hidden'});
        assert.deepEqual(errors,[]);
        if(process.env.GOOSEDESK_TEST_SCREENSHOTS){
            const file=join(process.env.GOOSEDESK_TEST_SCREENSHOTS,'daily-dark.png');
            mkdirSync(dirname(file),{recursive:true});
            await page.getByRole('button',{name:'In progress',exact:true}).click();
            await page.screenshot({path:file,animations:'disabled'});
        }
        console.log('light and dark / Russian, Ukrainian and English / no browser errors');
    } finally {await browser.close();}
})().catch(e=>{console.error(e.stack||e);process.exitCode=1;}).finally(async()=>{
    if(server.exitCode===null&&server.pid){server.kill();await once(server,'exit');}
    rmSync(home,{recursive:true,force:true});
});

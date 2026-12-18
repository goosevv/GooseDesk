// Real API, SQLite and built WASM; never reads or writes the user's workspace.
const assert=require('node:assert/strict');
const {mkdtempSync,rmSync}=require('node:fs');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {tmpdir}=require('node:os');
const {resolve,join}=require('node:path');
const {chromium}=require(process.env.GOOSEDESK_TEST_PLAYWRIGHT||'playwright');
const root=resolve(__dirname,'../../..');
const temp=mkdtempSync(join(tmpdir(),'goosedesk-comments-'));
const executable=process.env.GOOSEDESK_TEST_EXE||join(root,'target/debug',process.platform==='win32'?'goosedesk-server.exe':'goosedesk-server');
const web=process.env.GOOSEDESK_TEST_WEB||join(root,'crates/ui/dist');
const child=spawn(executable,[],{cwd:root,env:{...process.env,GOOSEDESK_PORT:'0',GOOSEDESK_SEED_DEMO:'0',
  GOOSEDESK_WEB_DIR:web,GOOSEDESK_DB_PATH:join(temp,'workspace.sqlite')},stdio:['ignore','pipe','inherit']});
const fixtureComments=[{id:'old-first',text:'Залишити початок'},{id:'remove-one',text:'Duplicate text'},{id:'old-last',text:'Duplicate text'}];
const single=[{id:'solo-id',text:'Only on this card'}];
const node=(id,title,comments)=>({id,title,comments,parent_id:null,kind:'task',status:'todo'});
const fixture={revision:0,projects:[{id:'p',title:'Notes',trees:[{id:'t',title:'Tree',nodes:[
  node('many','Three local comments',fixtureComments),node('one','Just one comment',single)
]}]}]};
const labels={
  ru:['Удалить комментарий','Удалить этот комментарий?','Удалить','Отменить действие'],
  uk:['Видалити коментар','Видалити цей коментар?','Видалити','Скасувати дію'],
  en:['Delete comment','Delete this comment?','Delete','Undo'],
};

(async()=>{
  const [output]=await once(child.stdout,'data');
  const url=String(output).match(/http:\/\/127\.0\.0\.1:\d+/)?.[0];
  assert.ok(url,String(output));
  const fetchWorkspace=()=>fetch(url+'/api/workspace').then(r=>r.json());
  const put=state=>fetch(url+'/api/workspace',{method:'PUT',headers:{'Content-Type':'application/json'},body:JSON.stringify(state)});
  const seeded=await put(fixture);assert.equal(seeded.status,200,await seeded.text());
  const entries=(w,id)=>w.projects[0].trees[0].nodes.find(n=>n.id===id).comments||[];
  const browser=await chromium.launch({headless:true,...(process.env.GOOSEDESK_TEST_CHROMIUM?{
    executablePath:process.env.GOOSEDESK_TEST_CHROMIUM,args:['--no-sandbox','--disable-dev-shm-usage']}: {})});
  try{
    for(const [lang,[deleteText,confirmText,okText,undoText]] of Object.entries(labels)){
      const page=await browser.newPage({viewport:{width:1000,height:730},reducedMotion:'reduce'});
      const errors=[];page.on('pageerror',e=>errors.push(e.message));
      const ready=async()=>page.locator('.map-grid.canvas-ready').waitFor();
      const comments=page.locator('.canvas-comments');
      const ids=async()=>comments.locator('li').evaluateAll(rows=>rows.map(row=>row.dataset.commentId));
      const focus=id=>page.waitForFunction(x=>document.activeElement?.id===x,id);
      const choose=async(id)=>{
        await page.locator('#canvas-node-'+id).click();
        await comments.locator('summary').click();
      };
      const pickDelete=id=>page.locator('#comment-delete-'+id);
      const confirm=page.getByRole('group',{name:confirmText,exact:true});
      const undo=page.getByRole('button',{name:undoText,exact:true});
      page.setDefaultTimeout(6500);
      await page.addInitScript(lang=>{
        localStorage.setItem('goosedesk.lang',lang);
        localStorage.setItem('goosedesk.theme',lang==='ru'?'light':'dark');
      },lang);
      await page.goto(url);
      await ready();
      await choose('many');
      assert.deepEqual(await ids(),fixtureComments.map(c=>c.id));
      assert.equal(await pickDelete('remove-one').getAttribute('aria-label'),deleteText+' 2');
      await pickDelete('remove-one').click();
      await confirm.waitFor();
      await focus('comment-cancel-remove-one');
      await page.keyboard.press('Escape');
      await confirm.waitFor({state:'hidden'});
      await focus('comment-delete-remove-one');
      assert.deepEqual(await ids(),fixtureComments.map(c=>c.id));
      const before=await fetchWorkspace();
      const selectedBefore=await page.locator('.node.selected').getAttribute('id');
      const cameraBefore=await page.locator('.map-grid').evaluate(el=>[el.scrollLeft,el.scrollTop]);
      await pickDelete('remove-one').press('Enter');
      await confirm.waitFor();
      let release;
      // Hold only the next write long enough to verify a second comment cannot be deleted while busy.
      const gate=new Promise(resolve=>{release=resolve;});
      const intercept=async(route)=>{
        if(route.request().method()==='PUT')await gate;
        await route.continue();
      };
      await page.route('**/api/workspace',intercept);
      await confirm.getByRole('button',{name:okText,exact:true}).click();
      try { await page.waitForFunction(()=>document.querySelector('#comment-delete-old-last')?.disabled); }
      finally{release();}
      await page.waitForFunction(()=>!document.querySelector('#comment-delete-remove-one'));
      await page.unroute('**/api/workspace',intercept);
      await focus('comment-delete-old-last');
      const after=await fetchWorkspace();
      assert.equal(after.revision,before.revision+1);
      assert.deepEqual(entries(after,'many'),[fixtureComments[0],fixtureComments[2]]);
      assert.deepEqual(entries(after,'one'),single);
      assert.equal(await page.locator('.node.selected').getAttribute('id'),selectedBefore);
      assert.deepEqual(await page.locator('.map-grid').evaluate(el=>[el.scrollLeft,el.scrollTop]),cameraBefore);
      await page.reload();
      await ready();
      await comments.locator('summary').click();
      assert.deepEqual(await ids(),['old-first','old-last']);
      await undo.click();
      await page.waitForFunction(()=>!!document.querySelector('[data-comment-id="remove-one"]'));
      assert.deepEqual((await fetchWorkspace()).projects,before.projects,
        'Undo must restore full content and order including the duplicate text');
      assert.deepEqual(await ids(),fixtureComments.map(c=>c.id));
      await choose('one');
      await pickDelete('solo-id').click();
      await confirm.getByRole('button',{name:okText,exact:true}).click();
      await comments.waitFor({state:'hidden'});
      await focus('inspector-edit');
      assert.deepEqual(entries(await fetchWorkspace(),'one'),[]);
      await undo.click();
      await comments.waitFor({state:'attached'});
      assert.deepEqual(entries(await fetchWorkspace(),'one'),single);

      if(lang==='en'){
        // A pending deletion cannot overwrite a newer revision issued outside this view.
        await choose('many');
        await pickDelete('remove-one').click();
        const concurrent=await fetchWorkspace();
        concurrent.projects[0].trees[0].nodes[1].notes='a newer edit';
        assert.equal((await put(concurrent)).status,200);
        await confirm.getByRole('button',{name:okText,exact:true}).click();
        await page.getByRole('alert').filter({hasText:'The workspace changed'}).waitFor();
        const current=await fetchWorkspace();
        assert.deepEqual(entries(current,'many'),fixtureComments);
        assert.equal(current.projects[0].trees[0].nodes[1].notes,'a newer edit');
        await page.reload();await ready();
        // In an AI preview, comments stay readable but mutation controls are disabled.
        await page.getByRole('button',{name:'For AI',exact:true}).click();
        await page.getByRole('button',{name:'Paste changes',exact:true}).click();
        await page.locator('textarea.patch-input').fill(JSON.stringify({
          base_revision:current.revision,project_id:'p',tree_id:'t',
          operations:[{op:'update',id:'many',title:'Proposed title'}]
        }));
        await page.getByRole('button',{name:'Preview',exact:true}).click();
        await page.locator('.preview-banner').waitFor();
        assert.equal(await pickDelete('remove-one').isEnabled(),false);
        assert.deepEqual(await fetchWorkspace(),current);
      }
      assert.deepEqual(errors,[]);
      await page.close();
    }
    console.log('PASS: per-ID delete with duplicate comment text, three locales, Escape, focus after middle/last, busy/preview read-only, stale revision, reload, exact Undo and no other card edit.');
  }finally{await browser.close();}
})().catch(e=>{console.error(e);process.exitCode=1;}).finally(async()=>{
  const done=once(child,'exit');child.kill();await done;rmSync(temp,{recursive:true,force:true});
});

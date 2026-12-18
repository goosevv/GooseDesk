// Smoke for the preview canvas being disposed before its initial animation frame.
const assert=require("node:assert/strict");
const {spawn}=require("node:child_process");
const {mkdtempSync,rmSync}=require("node:fs");
const {tmpdir}=require("node:os");
const {join,resolve}=require("node:path");
const {chromium}=require(process.env.GOOSEDESK_TEST_PLAYWRIGHT || "playwright");
const root=process.env.GOOSEDESK_TEST_ROOT || resolve(__dirname,"../../..");
const temp=mkdtempSync(join(tmpdir(),"goosedesk-frame-smoke-"));
const child=spawn(process.env.GOOSEDESK_TEST_EXE || join(root,"target/debug/goosedesk-server"),[],
  {cwd:root,env:{...process.env,GOOSEDESK_PORT:"0",GOOSEDESK_DB_PATH:join(temp,"qa.sqlite")},stdio:["ignore","pipe","inherit"]});
const startup=new Promise((resolve,reject)=>{
  const t=setTimeout(()=>reject(Error("GooseDesk did not start")),8000);
  child.stdout.on("data",d=>{const m=d.toString().match(/http:\/\/127\.0\.0\.1:\d+/);if(m){clearTimeout(t);resolve(m[0]);}});
  child.once("error",reject);
});
(async()=>{
  const url=await startup;
  const options={};
  if(process.env.GOOSEDESK_TEST_CHROMIUM_HELPER){
    const h=(await import(process.env.GOOSEDESK_TEST_CHROMIUM_HELPER)).default;
    Object.assign(options,{executablePath:await h.executablePath(),args:['--no-sandbox','--disable-dev-shm-usage']});
  }
  const browser=await chromium.launch(options);
  try{
    const page=await browser.newPage();
    page.setDefaultTimeout(6000);
    const errors=[];
    page.on("pageerror",e=>errors.push(String(e)));
    await page.route("**/api/update/status",r=>r.fulfill({json:{current_version:"0.5.0"}}));
    await page.goto(url);
    await page.locator(".map-grid.canvas-ready").waitFor();
    await page.getByRole("button",{name:"Для ИИ",exact:true}).click();
    await page.getByRole("button",{name:"Вставить правки",exact:true}).click();
    await page.locator(".patch-input").waitFor();

    // Hold real app RAF callbacks while separate tasks trigger draft state updates.
    // page.evaluate and setTimeout do not depend on RAF unlike Playwright's click.
    const held=await page.evaluate(async()=>{
      const raf=window.requestAnimationFrame.bind(window);
      const pending=[];
      window.requestAnimationFrame=cb=>(pending.push(cb),pending.length);
      const flushTasks=()=>new Promise(r=>setTimeout(r,15));
      const canvas=document.querySelector(".map-grid");
      for(const data of ["U","Un","Uncommitted"]){
        const el=document.querySelector(".patch-input");
        el.value=data;
        el.dispatchEvent(new Event("input",{bubbles:true}));
        await flushTasks();
      }
      const stable=document.querySelector(".map-grid")===canvas;
      // Actual graph teardown remains possible even with no-op preview writes fixed.
      for(const tab of ["Список","Карта проекта","Список","Карта проекта"]){
        Array.from(document.querySelectorAll(".view-tabs button")).find(el=>el.textContent.trim()===tab).click();
        await flushTasks();
      }
      document.querySelector("#goosedesk-update-trigger").click();
      await flushTasks();
      window.requestAnimationFrame=raf;
      pending.forEach(cb=>raf(cb));
      await new Promise(r=>raf(()=>raf(r)));
      return {stable,count:pending.length};
    });
    await page.getByRole("dialog").waitFor();
    assert.deepEqual(errors,[]);
    assert.ok(held.stable,"draft keystrokes should not replace the map");
    assert.ok(held.count>=2,"test must exercise deferred callbacks");
    console.log("PASS: rapid draft input retains canvas, obsolete canvas frames are harmless, update modal opens");
  } finally{await browser.close();}
})().catch(e=>{console.error(e);process.exitCode=1;}).finally(()=>{
  child.once("exit",()=>rmSync(temp,{recursive:true,force:true}));child.kill();
});

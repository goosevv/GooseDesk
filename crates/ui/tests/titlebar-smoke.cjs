// Audit the generated application, not the user's browser or Windows session.
// Supply the same optional Playwright/Chromium env overrides as ux-smoke.cjs.
const assert=require("node:assert/strict");
const {spawn}=require("node:child_process");
const {mkdirSync,mkdtempSync,rmSync}=require("node:fs");
const {tmpdir}=require("node:os");
const {join,resolve}=require("node:path");
const {chromium}=require(process.env.GOOSEDESK_TEST_PLAYWRIGHT || "playwright");
const root=resolve(__dirname,"../../..");
const dir=mkdtempSync(join(tmpdir(),"goosedesk-caption-"));
const screenshots=process.env.GOOSEDESK_TEST_SCREENSHOTS;
if(screenshots)mkdirSync(screenshots,{recursive:true});
const server=spawn(process.env.GOOSEDESK_TEST_EXE || join(root,"target/debug",process.platform==="win32"?"goosedesk-server.exe":"goosedesk-server"),[],{
  cwd:root,env:{...process.env,GOOSEDESK_PORT:"0",GOOSEDESK_DB_PATH:join(dir,"workspace.sqlite")},stdio:["ignore","pipe","pipe"]
});
const ready=new Promise((yes,no)=>{
  const time=setTimeout(()=>no(Error("Local app did not start")),5000);
  server.stdout.on("data",chunk=>{const match=chunk.toString().match(/http:\/\/127\.0\.0\.1:\d+/); if(match){clearTimeout(time);yes(match[0]);}});
  server.stderr.on("data",chunk=>process.stderr.write(chunk));
  server.once("error",no);
});
async function state(item) {
  return item.evaluate(el=>{
    const s=getComputedStyle(el);
    return {color:s.color,background:s.backgroundColor,border:s.borderColor,shadow:s.boxShadow,
      outline:s.outlineWidth,outlineStyle:s.outlineStyle,focus:el.matches(":focus-visible")};
  });
}
function surface(v){return [v.color,v.background,v.border,v.shadow].join("|");}
async function audit(page, selectors, note){
  let count=0;
  for(const selector of selectors) {
    for(const item of await page.locator(selector).all()){
      if(!(await item.isVisible())||!(await item.isEnabled()))continue;
      const label=await item.getAttribute("aria-label")||((await item.textContent())||"").trim();
      await page.mouse.move(0,0);
      const before=await state(item);
      await item.hover();
      const hovered=await state(item);
      assert.notEqual(surface(hovered),surface(before),note+" hover "+selector+" "+label);
      let focusTarget=item;
      if(selector===".language-option") {
        // A real arrow press advances roving focus on the following render frame.
        await item.focus();
        const languageIds=["goosedesk-language-ru","goosedesk-language-uk","goosedesk-language-en"];
        const current=languageIds.indexOf(await item.getAttribute("id"));
        const next=languageIds[(current+1)%languageIds.length];
        await page.keyboard.press("ArrowDown");
        await page.waitForFunction(id=>document.activeElement.id===id,next);
        focusTarget=page.locator("#"+next);
      } else {
        await page.keyboard.press("Tab");
        await item.focus();
      }
      const focused=await state(focusTarget);
      assert.ok(focused.focus && parseFloat(focused.outline)>0 && focused.outlineStyle==="solid",note+" focus "+selector+" "+label+":"+JSON.stringify(focused));
      count++;
    }
  }
  return count;
}
(async()=>{
  const url=await ready, options={};
  if(process.env.GOOSEDESK_TEST_CHROMIUM_HELPER){
    const helper=(await import(process.env.GOOSEDESK_TEST_CHROMIUM_HELPER)).default;
    Object.assign(options,{executablePath:await helper.executablePath(),args:helper.args});
  }
  let controls=0;
  const errors=[];
  const browser=await chromium.launch(options);
  try {
    let requests=0;
    const portable=await browser.newPage();
    portable.on("request",req=>{if(req.url().includes("/api/window/"))requests++;});
    await portable.goto(url);
    await portable.getByRole("heading",{name:/Запуск сайта/}).waitFor();
    assert.equal(await portable.locator(".appbar").getAttribute("data-window-mode"),"web");
    assert.equal(await portable.locator(".window-controls").count(),0);
    assert.equal(requests,0);
    await portable.close();
    const page=await browser.newPage({viewport:{width:1366,height:864},reducedMotion:"reduce"});
    page.setDefaultTimeout(9000);
    page.on("pageerror",e=>errors.push(String(e)));
    await page.addInitScript(()=>{window.__GOOSEDESK_WINDOW_TOKEN="qa-titlebar-token-not-real";});
    const actions=[];
    let maximized=false;
    await page.route("**/api/window/status",route=>{
      assert.equal(route.request().headers()["x-goosedesk-window"],"qa-titlebar-token-not-real");
      return route.fulfill({json:{available:true,maximized}});
    });
    await page.route("**/api/window/action",route=>{
      assert.equal(route.request().headers()["x-goosedesk-window"],"qa-titlebar-token-not-real");
      const {action}=route.request().postDataJSON();
      actions.push(action);
      if(action==="toggle_maximize")maximized=!maximized;
      return route.fulfill({json:{available:true,maximized}});
    });
    await page.goto(url);
    const controlsGroup=page.getByRole("group",{name:"Управление окном",exact:true});
    await controlsGroup.waitFor();
    assert.equal(await controlTextWidth(page),3);
    const brand=page.locator(".caption-brand");
    const bar=await page.locator(".appbar").boundingBox(), mark=await brand.boundingBox();
    assert.equal(bar.y,mark.y);
    assert.equal(bar.height,mark.height);
    assert.equal(await brand.evaluate(el=>getComputedStyle(el).borderBottomWidth),"1px");
    assert.equal(await page.locator(".search-trigger").evaluate(el=>getComputedStyle(el,"::before").content),"none");
    await brand.click();
    assert.equal(actions.at(-1),"start_dragging");
    const drag=page.locator(".appbar-drag");
    await drag.click({position:{x:160,y:15}});
    await page.waitForFunction(()=>document.querySelector(".appbar[data-window-mode=native]"));
    assert.ok(actions.includes("start_dragging"));
    await page.getByRole("button",{name:"Свернуть окно",exact:true}).click();
    assert.equal(actions.at(-1),"minimize");
    await page.waitForFunction(()=>!document.querySelector(".window-button:nth-child(2)").disabled);
    await page.getByRole("button",{name:"Развернуть окно",exact:true}).press("Enter");
    await page.getByRole("button",{name:"Восстановить размер окна",exact:true}).waitFor();
    await drag.dblclick({position:{x:160,y:15}});
    await page.getByRole("button",{name:"Развернуть окно",exact:true}).waitFor();
    assert.equal(actions.filter(a=>a==="toggle_maximize").length,2);
    const count=actions.length;
    await page.getByRole("button",{name:"Переключить тему",exact:true}).click();
    assert.equal(actions.length,count,"interactive caption controls must never also drag");
    await page.getByRole("button",{name:"Для ИИ",exact:true}).click();
    await page.getByRole("button",{name:"Вставить правки",exact:true}).click();
    await page.getByRole("textbox",{name:"Вставьте JSON, который вернул ИИ",exact:true}).fill("test draft");
    await page.getByRole("button",{name:"Закрыть окно",exact:true}).click();
    const confirmation=page.getByRole("dialog",{name:"Закрыть окно",exact:true});
    await confirmation.waitFor();
    assert.equal(actions.includes("close"),false);
    await confirmation.getByRole("button",{name:"Отмена",exact:true}).press("Enter");
    await confirmation.waitFor({state:"hidden"});
    await page.getByRole("textbox",{name:"Вставьте JSON, который вернул ИИ",exact:true}).fill("");
    await page.locator(".ai-heading button").click();
    for(const theme of ["dark","light"]){
      assert.equal(await page.locator(".desk").getAttribute("data-theme"),theme);
      const slate=(await page.locator(".map-grid").evaluate(el=>getComputedStyle(el).backgroundColor)).match(/\d+/g).map(Number);
      if(theme==="dark")assert.ok(Math.max(...slate)-Math.min(...slate)<=7);
      await page.locator(".node").filter({hasText:"Собрать лендинг"}).click();
      const inspector=await page.locator(".inspector").boundingBox();
      assert.ok(inspector.y+inspector.height<=865,"inspector must fit within the 1366×864 workspace: "+JSON.stringify(inspector));
      if(screenshots)await page.screenshot({path:join(screenshots,"atlas-v040-"+theme+".png"),animations:"disabled"});
      controls+=await audit(page,[
        ".search-trigger",".rail-heading .icon-button",".project-link",".rail-new",
        ".update-link",".language-button",".appbar .icon-button",".window-button",
        ".project-heading .icon-button",".actions button",".tree-controls select",".tree-controls .icon-button",
        ".view-tabs button",".zoom button",
      ],theme+" primary view");
      await page.locator(".node").filter({hasText:"Собрать лендинг"}).click();
      controls+=await audit(page,[".inspector .secondary"],theme+" selected inspector");
      await page.getByRole("button",{name:"Для ИИ",exact:true}).click();
      await page.getByRole("button",{name:"Markdown",exact:true}).click();
      await page.waitForFunction(()=>document.querySelector(".exported")?.textContent.includes("Собрать лендинг"));
      controls+=await audit(page,[".ai-heading button",".ai-tabs button",".scope-field select",".ai-buttons button"],theme+" AI controls");
      await page.locator(".ai-heading button").click();
      await page.getByRole("button",{name:"Новая ветка",exact:true}).click();
      controls+=await audit(page,[".modal-top button",".modal input",".modal textarea",".modal select",".modal-actions button"],theme+" forms");
      await page.keyboard.press("Escape");
      await page.getByRole("dialog").waitFor({state:"hidden"});
      await page.getByRole("button",{name:"Язык",exact:true}).click();
      controls+=await audit(page,[".language-option"],theme+" language choices");
      await page.keyboard.press("Escape");
      await page.getByRole("menu").waitFor({state:"hidden"});
      await page.getByRole("button",{name:"Открыть поиск",exact:true}).click();
      controls+=await audit(page,[".finder .icon-button",".search-hit"],theme+" finder");
      await page.keyboard.press("Escape");
      if(theme==="dark")await page.getByRole("button",{name:"Переключить тему",exact:true}).click();
    }
    const closeSent=page.waitForResponse(res=>res.url().endsWith("/api/window/action")
      && res.request().method()==="POST" && res.request().postDataJSON().action==="close");
    await page.getByRole("button",{name:"Закрыть окно",exact:true}).click();
    assert.equal((await closeSent).status(),200);
    assert.ok(actions.includes("close"));
    await page.setViewportSize({width:720,height:500});
    assert.ok(await controlsGroup.isVisible());
    let rightClip=await controlsGroup.boundingBox();
    assert.ok(rightClip.x+rightClip.width<=721,"window buttons can't spill at minimum window width");
    const inspectorSmall=await page.locator(".inspector").boundingBox();
    const editSmall=await page.getByRole("button",{name:"Редактировать",exact:true}).boundingBox();
    const childSmall=await page.getByRole("button",{name:"Добавить подзадачу",exact:true}).boundingBox();
    assert.ok(inspectorSmall.y+inspectorSmall.height<=501,"inspector must fit within 720×500: "+JSON.stringify(inspectorSmall));
    assert.ok(editSmall.y+editSmall.height<=501,"Edit must fit within 720×500: "+JSON.stringify(editSmall));
    assert.ok(childSmall.y+childSmall.height<=501,"Quick add must fit within 720×500: "+JSON.stringify(childSmall));
    if(screenshots)await page.screenshot({path:join(screenshots,"atlas-v040-compact-window.png"),animations:"disabled"});
    assert.deepEqual(errors,[]);
    console.log("Portable mode, protected native caption action simulation, double click, close draft guard, 720px fit.");
    console.log(controls+" control hover/focus observations across two themes; no JS errors.");
  } finally{await browser.close();}
})().catch(e=>{console.error(e);process.exitCode=1;}).finally(()=>{
  server.once("exit",()=>rmSync(dir,{recursive:true,force:true}));
  server.kill();
});
async function controlTextWidth(page){return page.locator(".window-controls button").count();}


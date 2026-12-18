// GooseDesk development-site UX smoke. No external network actions.
const assert=require("node:assert/strict");
const {spawn}=require("node:child_process");
const {mkdirSync,mkdtempSync,rmSync}=require("node:fs");
const {tmpdir}=require("node:os");
const {join,resolve}=require("node:path");
const {chromium}=require(process.env.GOOSEDESK_TEST_PLAYWRIGHT || "playwright");
const root=resolve(__dirname,"../../..");
const directory=mkdtempSync(join(tmpdir(),"goosedesk-ux-"));
const screenshot=process.env.GOOSEDESK_TEST_SCREENSHOTS;
if(screenshot)mkdirSync(screenshot,{recursive:true});
const child=spawn(process.env.GOOSEDESK_TEST_EXE || join(root,"target/debug",process.platform==="win32"?"goosedesk-server.exe":"goosedesk-server"),[],{cwd:root,env:{...process.env,GOOSEDESK_PORT:"0",GOOSEDESK_DB_PATH:join(directory,"qa.sqlite3")},stdio:["ignore","pipe","pipe"]});
const startup=new Promise((resolve,reject)=>{
  const timer=setTimeout(()=>reject(Error("Test server did not start")),5000);
  child.stdout.on("data",chunk=>{const match=chunk.toString().match(/http:\/\/127\.0\.0\.1:\d+/);if(match){clearTimeout(timer);resolve(match[0]);}});
  child.stderr.on("data",chunk=>process.stderr.write(chunk));
  child.once("error",reject);
});
(async()=>{
  const url=await startup;
  const options={};
  if(process.env.GOOSEDESK_TEST_CHROMIUM_HELPER){
    const h=(await import(process.env.GOOSEDESK_TEST_CHROMIUM_HELPER)).default;
    Object.assign(options,{executablePath:await h.executablePath(),args:h.args});
  }
  const browser=await chromium.launch(options);
  try {
    const page=await browser.newPage({viewport:{width:1440,height:900}});
    page.setDefaultTimeout(6000);
    const errors=[];
    page.on("pageerror",e=>errors.push(String(e)));
    await page.goto(url);
    await page.getByRole("heading",{name:/Запуск сайта/}).waitFor();
    assert.ok((await page.locator(".appbar").boundingBox()).height<=50);
    assert.ok((await page.locator(".inspector").boundingBox()).height<=100);
    if(screenshot)await page.screenshot({path:join(screenshot,"atlas-polished-light.png"),animations:"disabled"});
    await page.getByRole("button",{name:"Переключить тему",exact:true}).click();
    const surface=await page.locator(".map-grid").evaluate(el=>getComputedStyle(el).backgroundColor);
    const channels=surface.match(/\d+/g).map(Number);
    assert.ok(Math.max(...channels)-Math.min(...channels)<=7, "dark canvas must be charcoal "+surface);
    if(screenshot)await page.screenshot({path:join(screenshot,"atlas-polished-dark.png"),animations:"disabled"});
    await page.getByRole("button",{name:"Язык",exact:true}).press("ArrowDown");
    await page.getByRole("menuitemradio",{name:"RU Русский"}).waitFor();
    await page.waitForFunction(()=>document.activeElement.id==="goosedesk-language-ru");
    await page.keyboard.press("End");
    await page.waitForFunction(()=>document.activeElement.id==="goosedesk-language-en");
    await page.keyboard.press("Escape");
    await page.waitForFunction(()=>document.activeElement.id==="goosedesk-language-trigger");
    assert.equal(await page.getByRole("menu").count(),0);
    await page.getByRole("button",{name:"Язык",exact:true}).click();
    if(screenshot)await page.screenshot({path:join(screenshot,"atlas-polished-languages.png"),animations:"disabled"});
    await page.getByRole("heading",{name:/Запуск сайта/}).click();
    assert.equal(await page.getByRole("menu").count(),0);
    await page.getByRole("button",{name:"Новая ветка",exact:true}).click();
    await page.getByRole("textbox",{name:"Название",exact:true}).fill("UX test");
    await page.getByRole("button",{name:"Сохранить",exact:true}).click();
    await page.locator(".appbar-status").getByText("Сохранено",{exact:true}).waitFor();
    await page.getByRole("button",{name:"Язык",exact:true}).click();
    await page.getByRole("menuitemradio",{name:"EN English"}).click();
    await page.locator(".appbar-status").getByText("Saved",{exact:true}).waitFor();
    assert.ok((await page.locator(".appbar-status").boundingBox()).y<50);
    await page.waitForFunction(()=>!document.querySelector(".appbar-status").textContent.trim());
    const small=await browser.newPage({viewport:{width:390,height:780}});
    await small.goto(url);
    await small.getByRole("heading",{name:/Запуск сайта/}).waitFor();
    assert.ok((await small.locator(".body").boundingBox()).width>=380);
    assert.ok((await small.locator(".map-grid").boundingBox()).width>=380);
    assert.ok((await small.locator(".project-head").boundingBox()).height<180);
    await small.close();
    console.log("charcoal/light, compact desktop and mobile chrome, accessible language menu, transient live localized status");
    await page.getByRole("button",{name:"Check for updates",exact:false}).click();
    const releases=page.getByRole("link",{name:"Open releases",exact:true});
    await releases.waitFor();
    assert.equal(await releases.getAttribute("href"),"https://github.com/goosevv/GooseDesk/releases/latest");
    await page.getByRole("button",{name:"Close",exact:true}).click();

    let checks=0,installs=0;
    await page.route("**/api/update/status",r=>r.fulfill({json:{current_version:"0.3.0"}}));
    await page.route("**/api/update/check",r=>{assert.deepEqual(r.request().postDataJSON(),{});checks++;return r.fulfill({json:{status:"ready",current_version:"0.3.0",version:"0.4.0",token:"test-not-secret"}});});
    await page.route("**/api/update/install",r=>{assert.deepEqual(r.request().postDataJSON(),{version:"0.4.0",token:"test-not-secret"});installs++;return r.fulfill({json:{status:"starting"}});});
    await page.reload();
    await page.getByRole("button",{name:"For AI",exact:true}).click();
    await page.getByRole("button",{name:"Paste changes",exact:true}).click();
    await page.getByRole("textbox",{name:"Paste the JSON returned by AI",exact:true}).fill("Uncommitted");
    await page.getByRole("button",{name:"Check for updates",exact:false}).click();
    assert.equal(checks,0);
    await page.getByRole("button",{name:"Check now",exact:true}).click();
    await page.getByText("Available version 0.4.0",{exact:true}).waitFor();
    assert.equal(checks,1);
    assert.equal(installs,0);
    assert.ok(await page.getByRole("button",{name:"Download and install",exact:true}).isDisabled());
    await page.locator(".update-dialog").getByRole("button",{name:"Close",exact:true}).click();
    await page.getByRole("textbox",{name:"Paste the JSON returned by AI",exact:true}).fill("");
    await page.getByRole("button",{name:"Check for updates",exact:false}).click();
    await page.getByRole("button",{name:"Download and install",exact:true}).click();
    await page.getByText("Opening the installer…",{exact:true}).waitFor();
    assert.equal(installs,1);
    assert.deepEqual(errors,[]);
    console.log("browser fallback and simulated native update check/install with dirty draft guard");
  } finally {await browser.close();}
})().catch(error=>{console.error(error);process.exitCode=1;}).finally(()=>{
  child.once("exit",()=>rmSync(directory,{recursive:true,force:true}));
  child.kill();
});


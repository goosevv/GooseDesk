// Optional browser smoke test. Run after `trunk build --release --locked` and `cargo build --locked` from repo root.
// Node: install Playwright plus Chromium; override executable paths for CI as needed.
const assert=require("node:assert/strict");
const {spawn}=require("node:child_process");
const {mkdirSync,mkdtempSync,rmSync}=require("node:fs");
const {tmpdir}=require("node:os");
const {chromium}=require(process.env.GOOSEDESK_TEST_PLAYWRIGHT || "playwright");
const {join,resolve}=require("node:path");
const root=resolve(__dirname, "../../..");
const qa=mkdtempSync(join(tmpdir(),"goosedesk-browser-"));
const save=process.env.GOOSEDESK_TEST_SCREENSHOTS;
if(save)mkdirSync(save,{recursive:true});
const service=spawn(process.env.GOOSEDESK_TEST_EXE || join(root,"target/debug",process.platform==="win32"?"goosedesk-server.exe":"goosedesk-server"),[],{cwd:root,env:{...process.env,GOOSEDESK_PORT:"0",GOOSEDESK_DB_PATH:join(qa,"qa.sqlite3")},stdio:["ignore","pipe","pipe"]});
async function listening(){
  return new Promise((resolve,reject)=>{
    const timer=setTimeout(()=>reject(Error("Local server did not start")),5000);
    service.stdout.on("data",d=>{const m=d.toString().match(/http:\/\/127\.0\.0\.1:\d+/);if(m){clearTimeout(timer);resolve(m[0]);}});
    service.stderr.on("data",d=>process.stderr.write(d));service.once("error",reject);
  });
}
(async()=>{
  const url=await listening();
  let chromiumOptions={};
  if(process.env.GOOSEDESK_TEST_CHROMIUM_HELPER){
    const helper=(await import(process.env.GOOSEDESK_TEST_CHROMIUM_HELPER)).default;
    chromiumOptions={executablePath:await helper.executablePath(),args:helper.args};
  }
  const browser=await chromium.launch(chromiumOptions);
  try {
    const context=await browser.newContext({viewport:{width:1440,height:930}});
    const page=await context.newPage(); page.setDefaultTimeout(5000); const errors=[];
    async function chooseLanguage(label, choice) {
      await page.getByRole("button",{name:label,exact:true}).click();
      await page.getByRole("menuitemradio",{name:choice}).click();
    }

    page.on("pageerror",e=>errors.push(String(e)));
    page.on("response",r=>{if(r.status()>=400) console.log("HTTP",r.status(),r.url())});
    await page.goto(url);
    await page.getByRole("heading",{name:"GooseTV · демо",exact:true}).waitFor();
    let W=()=>page.request.get(url+"/api/workspace").then(r=>r.json());
    console.log("loaded",await page.locator(".node").count(),"nodes", (await W()).revision);
    assert.equal(await page.locator(".node").count(),5);
    if(save)await page.screenshot({path:join(save,"atlas-light.png"),animations:"disabled"});
    await page.getByRole("button",{name:"Переключить тему",exact:true}).click();
    assert.equal(await page.locator(".desk").getAttribute("data-theme"),"dark");
    if(save)await page.screenshot({path:join(save,"atlas-dark.png"),animations:"disabled"});
    const toggle=page.getByRole("button",{name:"Свернуть ветку",exact:true}).last();
    assert.equal(await page.getByRole("button",{name:/Проверить обновления/}).getAttribute("aria-haspopup"),"dialog");
    await toggle.click();
    assert.ok((await page.locator(".node").count())<5);
    await page.getByRole("button",{name:"Развернуть ветку",exact:true}).click();
    assert.equal(await page.locator(".node").count(),5);
    console.log("theme and collapse/expand passed");
    await page.getByRole("button",{name:"Свернуть ветку",exact:true}).last().click();
    await page.keyboard.press("Control+k");
    const finder=page.getByRole("dialog",{name:"Поиск",exact:true});
    await finder.getByRole("searchbox",{name:"Проекты, деревья и задачи",exact:true}).fill("ПОСЛЕ HOME");
    await finder.getByRole("button",{name:/Продолжение просмотра.*Samsung/}).waitFor();
    await finder.getByRole("searchbox").press("Enter");
    await page.locator(".node.selected").filter({hasText:"Продолжение просмотра"}).waitFor();
    assert.equal(await page.locator(".node").count(),5);
    await page.reload();
    await page.locator(".node.selected").filter({hasText:"Продолжение просмотра"}).waitFor();
    console.log("Ctrl+K finds nested task, reveals it, and restores selection after reload");

    await page.getByRole("button",{name:"Для ИИ",exact:true}).click();
    await page.getByRole("button",{name:"Промпт",exact:true}).click();
    await page.waitForFunction(()=>document.querySelector(".exported")?.textContent.includes("base_revision"));
    assert.ok((await page.locator(".exported").textContent()).includes("demo-roadmap"));
    await page.getByRole("button",{name:"Вставить правки",exact:true}).click();
    await page.getByLabel("Вставьте JSON, который вернул ИИ").fill(JSON.stringify({base_revision:0,project_id:"demo-goosetv",tree_id:"demo-roadmap",operations:[{op:"update",id:"demo-resume",title:"QA: возврат к просмотру",status:"doing"}]},null,2));
    await page.getByRole("button",{name:"Предпросмотр",exact:true}).click();
    await page.getByText("Это предпросмотр. Правки ещё не сохранены",{exact:false}).waitFor();
    assert.ok((await page.locator(".node.affected").textContent()).includes("QA: возврат к просмотру"));
    assert.equal((await W()).revision,0);
    assert.equal((await W()).projects[0].trees[0].nodes.find(x=>x.id==="demo-resume").status,"todo");
    if(save)await page.screenshot({path:join(save,"atlas-ai-preview.png"),animations:"disabled"});
    const original=(await page.locator(".changes").textContent());
    await chooseLanguage("Язык","EN English");
    await page.getByRole("button",{name:"Apply",exact:true}).waitFor();
    assert.notEqual(await page.locator(".changes").textContent(),original);
    await chooseLanguage("Language","UK Українська");
    await page.getByRole("button",{name:"Застосувати",exact:true}).waitFor();
    assert.notEqual(await page.locator(".changes").textContent(),original);
    await chooseLanguage("Мова","RU Русский");
    await page.getByRole("button",{name:"Применить",exact:true}).click();
    await page.getByText("Правки применены",{exact:true}).waitFor();
    assert.equal((await W()).projects[0].trees[0].nodes.find(x=>x.id==="demo-resume").status,"doing");
    assert.equal(await page.locator(".node.affected").count(),0);
    await page.getByRole("button",{name:"Отменить действие",exact:true}).click();
    await page.getByText("Действие отменено",{exact:true}).waitFor();
    assert.equal((await W()).projects[0].trees[0].nodes.find(x=>x.id==="demo-resume").status,"todo");
    console.log("prompt, visible non-mutating preview, apply and undo passed");
    await page.locator(".node").filter({hasText:"Samsung"}).click();
    const scope=page.getByRole("combobox",{name:"Область экспорта и правок",exact:true});
    await scope.selectOption("branch");
    await page.getByRole("button",{name:"Промпт",exact:true}).click();
    await page.waitForFunction(()=>document.querySelector(".exported")?.textContent.includes("scope_node_id"));
    assert.ok((await page.locator(".exported").textContent()).includes("demo-tv"));
    assert.ok(!(await page.locator(".exported").textContent()).includes("demo-mobile"));
    await page.getByRole("button",{name:"Вставить правки",exact:true}).click();
    const scoped={base_revision:(await W()).revision,project_id:"demo-goosetv",tree_id:"demo-roadmap",operations:[{op:"update",id:"demo-resume",title:"Scoped QA",status:"done"}]};
    await page.getByLabel("Вставьте JSON, который вернул ИИ").fill(JSON.stringify({...scoped,scope_node_id:"demo-mobile"}));
    await page.getByRole("button",{name:"Предпросмотр",exact:true}).click();
    await page.getByRole("alert").filter({hasText:"Правки для другой ветки"}).waitFor();
    await page.getByLabel("Вставьте JSON, который вернул ИИ").fill(JSON.stringify(scoped));
    await page.getByRole("button",{name:"Предпросмотр",exact:true}).click();
    await page.locator(".node.affected").filter({hasText:"Scoped QA"}).waitFor();
    assert.equal(await scope.isDisabled(),true);
    await page.locator(".node").filter({hasText:"Android TV"}).click();
    await page.getByRole("button",{name:"Применить",exact:true}).click();
    await page.getByText("Правки применены",{exact:true}).waitFor();
    assert.equal((await W()).projects[0].trees[0].nodes.find(x=>x.id==="demo-resume").status,"done");
    await page.getByRole("button",{name:"Точки восстановления",exact:true}).click();
    await page.locator(".checkpoint").first().getByRole("button",{name:"Предпросмотр",exact:true}).click();
    await page.getByText("Предпросмотр восстановления",{exact:false}).waitFor();
    assert.equal((await W()).projects[0].trees[0].nodes.find(x=>x.id==="demo-resume").status,"done");
    await page.getByRole("button",{name:"Восстановить",exact:true}).click();
    await page.waitForFunction(()=>!document.querySelector(".preview-banner"));
    assert.equal((await W()).projects[0].trees[0].nodes.find(x=>x.id==="demo-resume").status,"todo");
    console.log("branch export, mismatch block, pinned patch scope, non-mutating checkpoint preview and restore passed");

    await page.getByRole("button",{name:"Закрыть",exact:true}).click();
    await page.getByRole("button",{name:"Новая ветка",exact:true}).click();
    await page.getByRole("textbox",{name:"Название",exact:true}).waitFor();
    await page.waitForFunction(()=>document.activeElement?.getAttribute("name")==="title");
    await page.getByRole("button",{name:"Сохранить",exact:true}).focus();
    await page.keyboard.press("Tab");
    await page.waitForFunction(()=>document.activeElement?.getAttribute("aria-label")==="Закрыть");
    await page.getByRole("textbox",{name:"Название",exact:true}).fill("QA ветка");
    await page.getByRole("button",{name:"Сохранить",exact:true}).click();
    await page.getByRole("button",{name:"QA ветка В планах",exact:true}).waitFor();
    await page.getByRole("button",{name:"Редактировать",exact:true}).click();
    await page.getByRole("combobox",{name:"Родительская ветка",exact:true}).selectOption("demo-tv");
    await page.getByRole("textbox",{name:"Заметки",exact:true}).fill("Проверка формы");
    await page.getByRole("button",{name:"Сохранить",exact:true}).click();
    await page.getByText("Проверка формы",{exact:true}).waitFor();
    let node=(await W()).projects[0].trees[0].nodes.find(x=>x.title==="QA ветка");
    assert.equal(node.parent_id,"demo-tv");
    await chooseLanguage("Язык","UK Українська");
    await page.getByRole("button",{name:"Нова гілка",exact:true}).waitFor();
    await chooseLanguage("Мова","EN English");
    await page.getByRole("button",{name:"New branch",exact:true}).waitFor();
    await page.reload();
    await page.getByRole("button",{name:"New branch",exact:true}).waitFor();
    assert.equal(await page.locator(".desk").getAttribute("data-theme"),"dark");
    console.log("branch creation, editable parent, and RU/UK/EN settings passed");
    const reduced=await context.newPage();
    await reduced.emulateMedia({reducedMotion:"reduce"});
    await reduced.goto(url);
    await reduced.getByRole("heading",{name:"GooseTV · демо",exact:true}).waitFor();
    assert.equal(await reduced.locator(".node").first().evaluate(e=>getComputedStyle(e).animationName),"none");
    assert.deepEqual(errors,[]);
    const mobile=await browser.newPage({viewport:{width:390,height:850}});
    await mobile.goto(url);
    await mobile.getByRole("button",{name:"Показать боковую панель",exact:true}).click();
    await mobile.getByRole("button",{name:"Скрыть боковую панель",exact:true}).waitFor();
    console.log("mobile menu, keyboard tab trap, reduced motion, and no page JS errors passed");
  } finally { await browser.close(); }
})().catch(e=>{console.error(e);process.exitCode=1;}).finally(()=>{service.once("exit",()=>rmSync(qa,{recursive:true,force:true}));service.kill();});


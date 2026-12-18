// Run against the real local Rust API and built UI; uses a disposable database.
const assert = require("node:assert/strict");
const {spawn} = require("node:child_process");
const {mkdtempSync, rmSync} = require("node:fs");
const {tmpdir} = require("node:os");
const {join, resolve} = require("node:path");
const {chromium} = require(process.env.GOOSEDESK_TEST_PLAYWRIGHT || "playwright");
const root = resolve(__dirname, "../../..");
const tmp = mkdtempSync(join(tmpdir(), "goosedesk-preview-diff-"));
const bin = process.env.GOOSEDESK_TEST_EXE || join(root,"target/debug/goosedesk-server");
const server = spawn(bin, [], {cwd:root, env:{...process.env,
  GOOSEDESK_PORT:"0",GOOSEDESK_WEB_DIR:join(root,"crates/ui/dist"),GOOSEDESK_DB_PATH:join(tmp,"workspace.sqlite")
},stdio:["ignore","pipe","inherit"]});
function listen() {
  return new Promise((ok, bad) => {
    const timer = setTimeout(() => bad(Error("GooseDesk did not start")),10000);
    server.stdout.on("data", buf => {
      const url = buf.toString().match(/http:\/\/127\.0\.0\.1:\d+/);
      if (url) { clearTimeout(timer); ok(url[0]); }
    });
    server.once("error", bad);
  });
}
(async () => {
  const url = await listen();
  const cfg = {};
  if (process.env.GOOSEDESK_TEST_CHROMIUM_HELPER) {
    const helper = (await import(process.env.GOOSEDESK_TEST_CHROMIUM_HELPER)).default;
    Object.assign(cfg,{executablePath:await helper.executablePath(),args:helper.args});
  }
  const browser = await chromium.launch(cfg);
  try {
    const page = await browser.newPage({viewport:{width:1440,height:930}});
    page.setDefaultTimeout(8000);
    const api = async () => (await page.request.get(url+"/api/workspace")).json();
    const {withNestedLanding}=require("./demo-fixture.cjs");
    await withNestedLanding(page.request,url);
    const snapshot = await api();
    const find = ws => ws.projects[0].trees[0].nodes.find(n=>n.id==="qa-landing-mobile");
    find(snapshot).notes = "Заметка до правки";
    find(snapshot).comments = [{id:"local-private",text:"LOCAL_COMMENT_NEVER_IN_DIFF"}];
    const seeded = await page.request.put(url+"/api/workspace",{data:snapshot});
    assert.equal(seeded.status(),200);
    const initial = await seeded.json();

    await page.goto(url);
    await page.locator("#canvas-node-demo-landing").click();
    await page.getByRole("button",{name:"Для ИИ",exact:true}).click();
    const scope=page.getByRole("combobox",{name:"Область экспорта и правок",exact:true});
    await scope.selectOption("branch");
    await page.getByRole("button",{name:"Вставить правки",exact:true}).click();
    const patch = {base_revision:initial.revision,project_id:"demo-launch",tree_id:"demo-launch-plan",operations:[
      {op:"update",id:"qa-landing-mobile",notes:"Строка <img src=no-request>\nЕщё строка",next_step:""},
      {op:"add",parent_id:"demo-landing",title:"Новая карточка",next_step:"Новый шаг"}
    ]};
    await page.getByLabel("Вставьте JSON, который вернул ИИ").fill(JSON.stringify(patch));
    await page.getByRole("button",{name:"Предпросмотр",exact:true}).click();

    const panel = page.getByRole("region",{name:"Изменения по карточкам"});
    const oldCard = panel.locator(".preview-card").filter({hasText:"Проверить мобильную версию"});
    const newCard = panel.locator(".preview-card").filter({hasText:"Новая карточка"});
    await oldCard.getByText("Заметка до правки",{exact:true}).waitFor();
    assert.ok((await oldCard.textContent()).includes("Строка <img src=no-request>\nЕщё строка"));
    assert.equal(await oldCard.locator("img").count(),0);
    assert.equal(await oldCard.getByText("Пусто",{exact:true}).count(),1);
    assert.equal(await newCard.getByRole("button").count(),0);
    assert.equal(await panel.getByText("LOCAL_COMMENT_NEVER_IN_DIFF").count(),0);
    assert.equal((await api()).revision,initial.revision);

    const jump = oldCard.getByRole("button",{name:"К карточке: Проверить мобильную версию"});
    await jump.focus();
    await page.keyboard.press("Enter");
    await page.locator("#canvas-node-qa-landing-mobile.selected").waitFor();
    await page.waitForFunction(()=>document.activeElement?.id==="canvas-node-qa-landing-mobile");
    await page.getByRole("button",{name:"Переключить тему",exact:true}).click();
    assert.equal(await page.locator(".desk").getAttribute("data-theme"),"dark");
    await oldCard.getByText("Было",{exact:true}).first().waitFor();
    for (const [button, menu, before, empty] of [["Язык","EN English","Before","Empty"],["Language","UK Українська","Було","Порожньо"]]) {
      await page.getByRole("button",{name:button,exact:true}).click();
      await page.getByRole("menuitemradio",{name:menu}).click();
      await page.locator(".preview-cards").getByText(before,{exact:true}).first().waitFor();
      await page.locator(".preview-cards").getByText(empty,{exact:true}).first().waitFor();
    }

    await page.getByRole("button",{name:"Мова",exact:true}).click();
    await page.getByRole("menuitemradio",{name:"RU Русский"}).click();
    assert.equal((await api()).revision,initial.revision);
    const apply = page.waitForRequest(req=>req.url().endsWith("/api/patch/apply") && req.method()==="POST");
    await page.getByRole("button",{name:"Применить",exact:true}).click();
    assert.equal((await apply).postDataJSON().scope_node_id,"demo-landing");
    await page.getByText("Правки применены",{exact:true}).waitFor();
    const saved = await api();
    assert.equal(saved.revision,initial.revision+1);
    assert.equal(find(saved).next_step,"");
    assert.equal(find(saved).comments[0].text,"LOCAL_COMMENT_NEVER_IN_DIFF");
    assert.equal(await page.locator(".preview-cards").count(),0);
    console.log("PASS: real preview before/after, exact text, keyboard focus, scoped confirmation, both themes, RU/UK/EN, no comment in diff, no write before Apply");
  } finally {
    await browser.close();
  }
})().catch(error=>{console.error(error);process.exitCode=1;}).finally(()=>{
  server.kill();
  rmSync(tmp,{recursive:true,force:true});
});

// Real GooseDesk UI/API smoke on a temporary workspace; no external requests.
const assert = require("node:assert/strict");
const { spawn } = require("node:child_process");
const { once } = require("node:events");
const { mkdtempSync, rmSync } = require("node:fs");
const { tmpdir } = require("node:os");
const { join, resolve } = require("node:path");
const { chromium } = require(process.env.GOOSEDESK_TEST_PLAYWRIGHT || "playwright");
const root = resolve(__dirname, "../../..");
const temp = mkdtempSync(join(tmpdir(), "goosedesk-status-"));
const db = join(temp, "status.sqlite3");
const web = process.env.GOOSEDESK_TEST_WEB || join(root, "crates", "ui", "dist");
const binary = process.env.GOOSEDESK_TEST_EXE || join(root, "target", "debug", process.platform === "win32" ? "goosedesk-server.exe" : "goosedesk-server");

function start(path) {
    const child = spawn(path, [], { cwd: root, env: {...process.env,
        GOOSEDESK_PORT: "0", GOOSEDESK_DB_PATH: db, GOOSEDESK_WEB_DIR: web,
        GOOSEDESK_SEED_DEMO: "0" }, stdio:["ignore", "pipe", "inherit"] });
    const url = new Promise((resolve, reject) => {
        const timeout = setTimeout(() => reject(Error("Local app did not start")), 6000);
        child.stdout.on("data", data => {
            const match = data.toString().match(/http:\/\/127\.0\.0\.1:\d+/);
            if (match) { clearTimeout(timeout); resolve(match[0]); }
        });
        child.once("error", err => { clearTimeout(timeout); reject(err); });
    });
    const close = async () => {
        if (child.exitCode !== null || child.signalCode !== null) return;
        const exited = once(child, "exit"); child.kill(); await exited;
    };
    return { url, close };
}
const node = (id, parent_id, title, status, extra = {}) =>
    ({ id, parent_id, title, kind: "task", status, notes: "", next_step: "", ...extra });
const fixture = { revision: 0, projects: [{id: "P", title: "Status fixture", trees: [{
    id: "T", title: "Test tree", nodes: [
        node("branch", null, "Status target", "doing", {notes:"local work", next_step:"Check state", comments:[{id:"note1", text:"PRIVATE_STATUS_NOTE"}]}),
        node("child", "branch", "A child retains its own status", "doing"),
        node("planned", null, "Other planned item", "todo"),
        node("finished", null, "Other completed item", "done")
    ]
}]}] };

const bootstrap = process.env.GOOSEDESK_TEST_LEGACY_EXE || binary;
let server, browser;
(async () => {
    server = start(bootstrap);
    let url = await server.url;
    let seed = await fetch(url+"/api/workspace", {method:"PUT",
        headers: {"Content-Type":"application/json"}, body: JSON.stringify(fixture)});
    assert.equal(seed.status, 200);
    await server.close();
    server = start(binary);
    url = await server.url;
    const env = process.env;
    const helper = env.GOOSEDESK_TEST_CHROMIUM_HELPER &&
        (await import(env.GOOSEDESK_TEST_CHROMIUM_HELPER)).default;
    browser = await chromium.launch(helper ?
        {executablePath:await helper.executablePath(), args:["--no-sandbox","--disable-dev-shm-usage"]} :
        {headless: true});
    const page = await browser.newPage({viewport:{width:1440,height:950}});
    page.setDefaultTimeout(6000);
    const errors = [];
    page.on("pageerror", e => errors.push(String(e)));
    const ws = async () => (await page.request.get(url+"/api/workspace")).json();
    const by = (w, id) => w.projects[0].trees[0].nodes.find(n => n.id === id);
    const menu = page.getByRole("menu", {name:"Действия с узлом"});
    const status = name => page.locator("#node-menu-status-"+name);
    const statusControl = page.locator("#node-menu-status-trigger");
    const statusMenu = page.locator("#node-status-submenu");
    const openStatus = async (via="click") => {
        await statusControl.waitFor();
        if(via==="click") await statusControl.click();
        else {await focus("node-menu-status-trigger");await page.keyboard.press(via);}
        await statusMenu.waitFor();
    };
    const canvas = page.locator("#canvas-node-branch");
    const card = (locator, code) => locator.locator('small[data-status="'+code+'"]');
    const focus = id => page.waitForFunction(id => document.activeElement.id===id, id);
    const getDot = locator => locator.evaluate(el =>
        getComputedStyle(el, "::before").backgroundColor.match(/\d+/g).slice(0,3).map(Number));
    const frozenBlue = async (locator) => {
        const c = await getDot(card(locator,"frozen"));
        assert.ok(c[2]>c[1] && c[1]>c[0], `not blue: ${c}`);
        return c;
    };

    await page.goto(url);
    await page.locator(".map-grid.canvas-ready").waitFor();
    const original = await ws();
    for (const id of ["branch","child","planned","finished"]) {
        assert.deepEqual(by(original, id), by(fixture,id));
    }
    await canvas.click({button:"right"});
    await menu.waitFor();
    assert.equal(await statusControl.getAttribute("aria-expanded"),"false");
    assert.equal(await statusMenu.isVisible(),false);
    await openStatus();
    assert.equal(await status("doing").getAttribute("aria-checked"),"true");
    await status("doing").click();
    await focus("canvas-node-branch");
    assert.equal((await ws()).revision,1,"unchanged status must not write");
    await canvas.press("Shift+F10");
    await menu.waitFor();
    await openStatus("ArrowRight");
    await focus("node-menu-status-doing");
    await page.keyboard.press("Home");
    await focus("node-menu-status-todo");
    await page.keyboard.press("Enter");
    await card(canvas,"todo").getByText("В планах",{exact:true}).waitFor();
    await focus("canvas-node-branch");
    assert.equal((await ws()).revision, 2);

    await canvas.press("Shift+F10");
    await openStatus("Enter");
    await focus("node-menu-status-todo");
    await page.keyboard.press("ArrowDown");
    await focus("node-menu-status-doing");
    await page.keyboard.press("Enter");
    await card(canvas,"doing").getByText("В работе",{exact:true}).waitFor();
    await focus("canvas-node-branch");
    assert.equal((await ws()).revision, 3);
    // The initial focus callback has not run when these two key events arrive together.
    await canvas.evaluate(el => {
        el.focus();
        const press = (key, shiftKey) =>
            el.dispatchEvent(new KeyboardEvent("keydown", {key, shiftKey, bubbles:true, cancelable:true}));
        press("F10",true);
        press("Escape",false);
    });
    await menu.waitFor({state:"hidden"});
    await focus("canvas-node-branch");
    await canvas.press("Shift+F10");
    await openStatus("Enter");
    await focus("node-menu-status-doing");
    await page.keyboard.press("Escape");
    await statusMenu.waitFor({state:"hidden"});
    await focus("node-menu-status-trigger");
    assert.equal(await menu.isVisible(),true);
    await page.keyboard.press("Escape");
    await menu.waitFor({state:"hidden"});
    await focus("canvas-node-branch");

    await canvas.click({button:"right"});
    await openStatus();
    await status("frozen").click();
    await card(canvas,"frozen").getByText("Заморожено",{exact:true}).waitFor();
    const child = page.locator("#canvas-node-child");
    await card(child,"frozen").waitFor();
    await child.click();
    await page.getByText("Заморожено родительской веткой",{exact:true}).waitFor();
    assert.equal(await page.locator(".next-card-link").count(),0);
    assert.equal(await page.locator('.connection[data-edge-target="child"]').getAttribute("data-edge-status"),"frozen");
    const light = await frozenBlue(canvas);
    await page.getByRole("button",{name:"Переключить тему",exact:true}).click();
    const dark = await frozenBlue(canvas);
    assert.notDeepEqual(light,dark);
    const frozen = await ws();
    assert.equal(frozen.revision,4);
    assert.deepEqual(by(frozen,"branch"),{...by(original,"branch"),status:"frozen"});
    for (const id of ["child","planned","finished"]) assert.deepEqual(by(frozen,id),by(original,id));
    await page.getByRole("button",{name:"В работе",exact:true}).click();
    const daily=page.getByRole("dialog",{name:"В работе",exact:true});
    await daily.waitFor();
    assert.equal(await daily.getByText("A child retains its own status",{exact:true}).count(),0);
    assert.equal(await daily.getByText("Status target",{exact:true}).count(),0);
    await page.keyboard.press("Escape");

    await page.reload();
    await card(canvas,"frozen").waitFor();
    assert.deepEqual(await ws(),frozen);
    await page.getByRole("button",{name:"Отменить действие",exact:true}).click();
    await card(canvas,"doing").waitFor();
    await card(child,"doing").waitFor();
    assert.equal((await ws()).revision,5);

    await page.getByRole("button",{name:"Список",exact:true}).click();
    const row = page.locator("#list-node-branch");
    await row.press("Shift+F10");
    await menu.waitFor();
    await openStatus();
    await status("frozen").click();
    await card(row,"frozen").waitFor();
    await card(page.locator("#list-node-child"),"frozen").waitFor();
    await focus("list-node-branch");
    for (const [button, option, menuLabel, frozenLabel] of [
        ["Язык","UK Українська","Дії з вузлом","Заморожено"],
        ["Мова","EN English","Node actions","Frozen"]
    ]) {
        await page.getByRole("button",{name:button,exact:true}).click();
        await page.getByRole("menuitemradio",{name:option,exact:true}).click();
        // The language picker restores focus on the next frame. Don't start the next
        // keyboard interaction while its pending restoration can still move focus.
        await focus("goosedesk-language-trigger");
        await row.press("Shift+F10");
        const localized = page.getByRole("menu",{name:menuLabel});
        await openStatus("Enter");
        await localized.getByRole("menuitemradio",{name:frozenLabel,checked:true}).waitFor();
        await focus("node-menu-status-frozen");
        await page.keyboard.press("ArrowLeft");
        await focus("node-menu-status-trigger");
        await page.keyboard.press("Escape");
        await localized.waitFor({state:"hidden"});
        await focus("list-node-branch");
    }

    const current = await ws();
    const patch = {base_revision:current.revision, project_id:"P", tree_id:"T", scope_node_id:"branch",
        operations:[{op:"update",id:"child",status:"frozen"}]};
    const preview = await page.request.post(url+"/api/patch/preview",{data:patch});
    assert.ok(preview.ok());
    const report=await preview.json();
    assert.equal(by(report.workspace,"child").status,"frozen");
    assert.ok(report.changes_en.some(line=>line.includes("Frozen")));
    assert.deepEqual(await ws(),current);
    const applied=await page.request.post(url+"/api/patch/apply",{data:patch});
    assert.ok(applied.ok());
    assert.equal(by(await applied.json(),"child").status,"frozen");
    const getExport=async format=>(await page.request.get(url+`/api/export?project_id=P&tree_id=T&scope_node_id=branch&format=${format}`)).text();
    assert.match(await getExport("markdown"),/frozen/);
    const prompt=await getExport("prompt");
    assert.match(prompt,/todo\|doing\|done\|frozen/);
    assert.doesNotMatch(prompt,/PRIVATE_STATUS_NOTE|Other completed item/);
    assert.deepEqual(errors,[]);
    console.log("PASS: 0.5.1 status database, keyboard + right-click map/list, current state no-op, blue both themes, RU/UK/EN, descendants and comments unchanged, reload/undo, queue exclusion, scoped frozen AI roundtrip.");
})().catch(error=>{ console.error(error); process.exitCode=1; }).finally(async()=>{
    if (browser) await browser.close();
    if (server) await server.close();
    rmSync(temp, {recursive:true, force:true});
});

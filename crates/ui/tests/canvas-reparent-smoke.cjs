// Run after `trunk build --release` and `cargo build -p goosedesk-server`.
const assert = require('node:assert/strict');
const { once } = require('node:events');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawn } = require('node:child_process');
const { chromium } = require(process.env.GOOSEDESK_TEST_PLAYWRIGHT || 'playwright');

const root = path.resolve(__dirname, '../../..');
const temp = fs.mkdtempSync(path.join(os.tmpdir(), 'goosedesk-reparent-'));
const exe = process.env.GOOSEDESK_TEST_EXE || path.join(root, 'target', 'debug',
  process.platform === 'win32' ? 'goosedesk-server.exe' : 'goosedesk-server');
const server = spawn(exe, [], {
  cwd: root,
  env: { ...process.env, GOOSEDESK_PORT: '0', GOOSEDESK_SEED_DEMO: '0',
    GOOSEDESK_WEB_DIR: process.env.GOOSEDESK_TEST_WEB || path.join(root, 'crates', 'ui', 'dist'),
    GOOSEDESK_DB_PATH: path.join(temp, 'test.sqlite') },
  stdio: ['ignore', 'pipe', 'inherit']
});
const node = (id, parent_id, extras = {}) => ({
  id, parent_id, title: id, kind: 'task', status: 'todo', notes: '', next_step: '', ...extras
});
const fixture = {
  revision: 0, projects: [{ id: 'p', title: 'Map project', trees: [{
    id: 'tree', title: 'Launch plan', nodes: [
      node('Launch', null), node('Draft', 'Launch', {
        status: 'frozen', notes: 'Do not flatten this branch.', next_step: 'Test the layout',
        comments: [{ id: 'feedback-qa', text: 'Preserve this comment' }]
      }), node('Proofread', 'Draft'), node('Images', 'Launch'),
      node('Publish', null), node('Test', 'Publish')
    ]
  }, {
    id: 'other', title: 'Other tree', nodes: [node('Other', null)]
  }] }]
};
const boxCenter = async loc => {
  const b = await loc.boundingBox();
  assert.ok(b);
  return [b.x + b.width / 2, b.y + b.height / 2];
};

async function run() {
  let timer;
  const url = await Promise.race([
    once(server.stdout, 'data').then(([chunk]) => String(chunk).match(/http:\/\/127\.0\.0\.1:\d+/)?.[0]),
    new Promise((_, reject) => {
      timer = setTimeout(() => reject(Error('Local test server did not start')), 6000);
      server.once('error', reject);
      server.once('exit', code => reject(Error('Local test server exited: ' + code)));
    })
  ]).finally(() => clearTimeout(timer));
  assert.ok(url);
  const state = () => fetch(url + '/api/workspace').then(res => res.json());
  const seed = await fetch(url + '/api/workspace', {
    method: 'PUT', headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(fixture)
  });
  assert.equal(seed.status, 200, await seed.text());
  const original = await state();
  let options = { headless: true };
  if (process.env.GOOSEDESK_TEST_CHROMIUM_HELPER) {
    const helper = (await import(process.env.GOOSEDESK_TEST_CHROMIUM_HELPER)).default;
    options = { ...options, executablePath: await helper.executablePath(), args: helper.args };
  } else if (process.env.GOOSEDESK_TEST_CHROMIUM) {
    options = { ...options, executablePath: process.env.GOOSEDESK_TEST_CHROMIUM,
      args: ['--no-sandbox', '--disable-dev-shm-usage'] };
  }
  const browser = await chromium.launch(options);
  try {
    const page = await browser.newPage({ viewport: { width: 1440, height: 940 }, reducedMotion: 'reduce' });
    const errors = [];
    page.setDefaultTimeout(6000);
    page.on('pageerror', e => errors.push(e.message));
    await page.addInitScript(() => localStorage.setItem('goosedesk.lang', 'en'));
    await page.goto(url);
    const grid = page.locator('.map-grid.canvas-ready');
    const card = name => page.locator('#canvas-node-' + name);
    const handle = name => page.locator('[data-parent-source=' + name + ']');
    const ready = () => grid.waitFor();
    await ready();
    assert.equal(await page.locator('.canvas-reparent-handle').count(), 6);
    await handle('Draft').press('Enter');
    const dialog = page.getByRole('dialog');
    await dialog.waitFor();
    await page.waitForFunction(() => document.activeElement.name === 'parent');
    const parentSelect = dialog.locator('select[name=parent]');
    assert.equal(await parentSelect.inputValue(), 'Launch');
    assert.deepEqual(await parentSelect.locator('option').evaluateAll(xs => xs.map(x => x.value)),
      ['', 'Launch', 'Images', 'Publish', 'Test']);
    const notes = dialog.locator('textarea');
    await notes.fill('Pressing Space in a textarea should not activate the connection handle');
    await notes.press('Space');
    assert.ok((await notes.inputValue()).endsWith(' '));
    await page.keyboard.press('Escape');
    await dialog.waitFor({ state: 'hidden' });
    assert.deepEqual(await state(), original);

    // No checkbox lives in this screen today, but future map controls must not become
    // gesture handles or accidentally start translating the canvas.
    const checkbox = await grid.evaluateHandle(el => {
      const control = document.createElement('input');
      control.type = 'checkbox';
      control.style.position = 'fixed';
      control.style.zIndex = '4';
      const { left, bottom } = el.getBoundingClientRect();
      control.style.left = (left + 70) + 'px';
      control.style.top = (bottom - 65) + 'px';
      el.append(control);
      return control;
    });
    const camera = () => grid.evaluate(el => [el.scrollLeft, el.scrollTop]);
    const originalCamera = await camera();
    await checkbox.asElement().click();
    assert.equal(await checkbox.evaluate(el => el.checked), true);
    await checkbox.asElement().press('Space');
    assert.equal(await checkbox.evaluate(el => el.checked), false);
    assert.deepEqual(await camera(), originalCamera);
    assert.deepEqual(await state(), original);
    await checkbox.evaluate(el => el.remove());

    const start = async source => {
      const p = await boxCenter(handle(source));
      await page.mouse.move(...p);
      await page.mouse.down();
    };
    const pointAt = async (loc, xOffset = 0, yOffset = 0) => {
      const [x, y] = await boxCenter(loc);
      await page.mouse.move(x + xOffset, y + yOffset, { steps: 8 });
    };
    const dragOnto = async (source, target, blocked = false) => {
      await start(source);
      await pointAt(card(target));
      await page.locator(`#canvas-node-${target}.parent-link-${blocked ? 'blocked' : 'target'}`).waitFor();
      await page.locator('.parent-link-preview').waitFor({ state: 'attached' });
    };
    for (const target of ['Draft', 'Proofread', 'Launch']) {
      await dragOnto('Draft', target, true);
      await page.mouse.up();
      assert.equal(await dialog.isVisible(), false);
      assert.deepEqual(await state(), original, 'A self, descendant or current-parent drop cannot save');
    }
    await dragOnto('Draft', 'Publish');
    await page.keyboard.press('Escape');
    await page.mouse.up();
    await page.locator('.parent-link-preview').waitFor({ state: 'detached' });
    assert.equal(await dialog.isVisible(), false);
    assert.deepEqual(await state(), original, 'Escape cancels even if the pointer later releases on a valid card');

    await dragOnto('Draft', 'Publish');
    await page.mouse.move(15, 38, { steps: 8 });
    await page.mouse.up();
    assert.deepEqual(await state(), original, 'Outside the map is not a parent target');

    await page.getByRole('button', { name: 'Zoom in', exact: true }).click();
    await pointAt(grid, 330, 160);
    await page.mouse.down();
    await pointAt(grid, 286, 130);
    await page.mouse.up();
    // Test actual node coordinate hit-testing after zoom and pan.
    const cardStyle = await card('Draft').getAttribute('style');
    await dragOnto('Draft', 'Publish');
    if (process.env.GOOSEDESK_TEST_SCREENSHOT) {
      await page.screenshot({ path: process.env.GOOSEDESK_TEST_SCREENSHOT });
    }
    const before = await state();
    assert.deepEqual(before, original, 'Hover must not save anything');
    assert.equal(await card('Draft').getAttribute('style'), cardStyle, 'Reparent preview must not move card body');
    const saved = page.waitForResponse(r => r.request().method() === 'PUT' && r.url().endsWith('/api/workspace'));
    await page.mouse.up();
    assert.equal((await saved).status(), 200);
    await page.waitForFunction(() => document.activeElement.id === 'canvas-node-Draft');
    const moved = await state();
    const expected = structuredClone(original);
    expected.revision++;
    expected.projects[0].trees[0].nodes.find(n => n.id === 'Draft').parent_id = 'Publish';
    assert.deepEqual(moved, expected, 'Only revision and parent ID should change; descendants, fields and order persist');

    await page.reload();
    await ready();
    assert.deepEqual(await state(), expected, 'Committed reparent survives reload');
    const undone = page.waitForResponse(r => r.request().method() === 'POST' && r.url().includes('/api/undo?'));
    await page.getByRole('button', { name: 'Undo', exact: true }).click();
    assert.equal((await undone).status(), 200);
    original.revision += 2;
    assert.deepEqual(await state(), original, 'Undo restores exactly the original links, nodes and sibling order');

    await page.getByRole('button', { name: 'For AI', exact: true }).click();
    await page.getByRole('button', { name: 'Paste changes', exact: true }).click();
    await page.getByRole('textbox', { name: 'Paste the JSON returned by AI' }).fill(JSON.stringify({
      base_revision: original.revision, project_id: 'p', tree_id: 'tree',
      operations: [{ op: 'update', id: 'Images', next_step: 'Confirm crop' }]
    }));
    await page.getByRole('button', { name: 'Preview', exact: true }).click();
    await page.getByText('Review AI changes', { exact: true }).waitFor();
    assert.equal(await page.locator('.canvas-reparent-handle:disabled').count(), 6);
    assert.equal(await handle('Draft').isVisible(), false);
    assert.deepEqual(await state(), original);
    await page.locator('.preview-banner button').click();
    for (const [lang, name] of [
      ['uk', 'Змінити батьківську гілку: Draft'],
      ['ru', 'Сменить родительскую ветку: Draft'],
      ['en', 'Change parent branch: Draft']
    ]) {
      await page.locator('#goosedesk-language-trigger').click();
      await page.locator('#goosedesk-language-' + lang).click();
      await page.getByRole('button', { name, exact: true }).waitFor();
    }
    assert.deepEqual(errors, []);
    console.log('PASS: keyboard parent picker, textarea and checkbox behavior, self/current/descendant rejection, Escape, outside drop, zoom/pan, exact state, reload, Undo, preview lock, RU/UK/EN.');
  } finally {
    await browser.close();
  }
}

run().catch(error => {
  console.error(error);
  process.exitCode = 1;
}).finally(() => server.kill());

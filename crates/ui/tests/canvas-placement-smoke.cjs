// Run after `trunk build --release` and `cargo build -p goosedesk-server`.
const assert = require('node:assert/strict');
const { once } = require('node:events');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawn } = require('node:child_process');
const { chromium } = require(process.env.GOOSEDESK_TEST_PLAYWRIGHT || 'playwright');

const root = path.resolve(__dirname, '../../..');
const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'goosedesk-placement-'));
const exe = process.env.GOOSEDESK_TEST_EXE || path.join(root, 'target', 'debug',
  process.platform === 'win32' ? 'goosedesk-server.exe' : 'goosedesk-server');
const app = spawn(exe, [], {
  cwd: root,
  env: { ...process.env, GOOSEDESK_PORT: '0', GOOSEDESK_SEED_DEMO: '1',
    GOOSEDESK_WEB_DIR: process.env.GOOSEDESK_TEST_WEB || path.join(root, 'crates', 'ui', 'dist'),
    GOOSEDESK_DB_PATH: path.join(dir, 'placement.sqlite') },
  stdio: ['ignore', 'pipe', 'inherit']
});

async function run() {
  let timer;
  const failure = new Promise((_, reject) => {
    timer = setTimeout(() => reject(Error('Local GooseDesk server timeout')), 8000);
    app.once('exit', code => reject(Error('Local GooseDesk server exited: ' + code)));
    app.once('error', reject);
  });
  const url = await Promise.race([once(app.stdout, 'data'), failure])
    .then(([chunk]) => String(chunk).match(/http:\/\/127\.0\.0\.1:\d+/)?.[0])
    .finally(() => clearTimeout(timer));
  assert.ok(url);
  let opts = { headless: true };
  if (process.env.GOOSEDESK_TEST_CHROMIUM_HELPER) {
    const helper = (await import(process.env.GOOSEDESK_TEST_CHROMIUM_HELPER)).default;
    opts = { ...opts, executablePath: await helper.executablePath(), args: helper.args };
  } else if (process.env.GOOSEDESK_TEST_CHROMIUM) {
    opts = { ...opts, executablePath: process.env.GOOSEDESK_TEST_CHROMIUM,
      args: ['--no-sandbox', '--disable-dev-shm-usage'] };
  }

  const browser = await chromium.launch(opts);
  try {
    const page = await browser.newPage({ viewport: { width: 1536, height: 950 } });
    page.setDefaultTimeout(6000);
    const errors = [];
    page.on('pageerror', e => errors.push(String(e)));
    const fixture = (id, kind = 'task', parent_id = null, comments = []) => ({
      id, title: id, kind, status: 'todo', parent_id, comments, notes: '', next_step: ''
    });
    const state = () => page.request.get(url + '/api/workspace').then(r => r.json());
    const setNodes = async nodes => {
      const w = await state();
      const tree = w.projects[0].trees[0];
      tree.nodes = nodes;
      const res = await page.request.put(url + '/api/workspace', { data: w });
      assert.equal(res.status(), 200, await res.text());
      return tree.id;
    };
    const tree = await setNodes([
      fixture('qa-move', 'task', null, [{ id: 'qa-comment', text: 'Збережений коментар' }]),
      fixture('qa-fixed-a'),
      fixture('qa-fixed-b'),
      fixture('qa-fixed-c', 'task', 'qa-fixed-a')
    ]);
    const grid = page.locator('.map-grid');
    const node = id => page.locator('#canvas-node-' + id);
    const zoom = page.locator('.zoom-number');
    const paint = () => page.evaluate(() => new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done))));
    const start = async () => {
      await page.locator('.map-grid.canvas-ready').waitFor();
      await page.evaluate(() => document.fonts.ready);
      await paint();
    };
    const cards = () => page.locator('.graph').evaluate(world => {
      const rect = world.getBoundingClientRect();
      const z = rect.width / world.offsetWidth;
      return Object.fromEntries([...world.querySelectorAll('.node')].map(el => {
        const r = el.getBoundingClientRect();
        return [el.id.replace('canvas-node-', ''), {
          x: parseInt(el.style.left), y: parseInt(el.style.top), w: r.width / z, h: r.height / z
        }];
      }));
    });
    const positions = () => page.locator('.graph .node').evaluateAll(els => Object.fromEntries(els.map(el =>
      [el.id.replace('canvas-node-', ''), [parseInt(el.style.left), parseInt(el.style.top)]])));
    const storage = () => page.evaluate(() => Object.fromEntries(
      Object.entries(localStorage).filter(([key]) => key.startsWith('goosedesk.canvas.'))));
    const setOffsets = offsets => page.evaluate(({ tree, offsets }) => {
      for (const [id, [x, y]] of Object.entries(offsets)) {
        localStorage.setItem('goosedesk.canvas.' + tree.length + ':' + tree + ':' + id, x + ',' + y);
      }
    }, { tree, offsets });
    const gap = (a, b) => Math.max(b.x - a.x - a.w, a.x - b.x - b.w,
      Math.abs(a.y - b.y) - (a.h + b.h) * 0.5);
    const clear = measured => {
      const moving = measured['qa-move'];
      for (const [id, other] of Object.entries(measured)) {
        if (id !== 'qa-move') assert.ok(gap(moving, other) >= 11.8, JSON.stringify({ id, moving, other }));
      }
    };
    const drag = async (id, x, y, during) => {
      const p = (await positions())[id];
      const r = await node(id).boundingBox();
      const g = await grid.boundingBox();
      const scale = (await zoom.textContent()).replace('%', '') / 100;
      const from = { x: r.x + r.width * .31, y: r.y + r.height * .44 };
      const to = { x: from.x + (x - p[0]) * scale, y: from.y + (y - p[1]) * scale };
      assert.ok([from, to].every(q => q.x >= g.x + 61 && q.x <= g.x + g.width - 61
        && q.y >= g.y + 61 && q.y <= g.y + g.height - 61), JSON.stringify({ from, to, g }));
      await page.mouse.move(from.x, from.y);
      await page.mouse.down();
      try {
        await page.mouse.move(to.x, to.y, { steps: 10 });
        await paint();
        if (during) await during();
      } finally {
        await page.mouse.up();
      }
      await paint();
    };

    await page.goto(url);
    await start();
    const original = await positions();
    const targets = { 'qa-move': [200, 300], 'qa-fixed-a': [520, 212],
      'qa-fixed-b': [520, 300], 'qa-fixed-c': [520, 388] };
    await setOffsets(Object.fromEntries(Object.entries(targets).map(([id,[x,y]]) =>
      [id, [x - original[id][0], y - original[id][1]]])));
    await page.reload();
    await start();
    const taller = () => page.addStyleTag({ content: '#canvas-node-qa-fixed-b { min-height: 86px !important }' });
    await taller();
    assert.deepEqual(await positions(), targets);
    const before = await state();
    const storageBefore = await storage();
    const collisions = async () => clear(await cards());

    await drag('qa-move', 310, 300, collisions);
    const partial = (await positions())['qa-move'];
    assert.ok(Math.abs(partial[0] - 273) <= 1 && partial[1] === 300, partial.join(','));
    await collisions();
    console.log('partial collision snaps sideways to nearest free placement with a 12-world-pixel gap');

    await drag('qa-move', 520, 300, collisions);
    const full = (await positions())['qa-move'];
    assert.equal(full[0], 520);
    assert.ok(full[1] <= 138 || full[1] >= 464, full.join(','));
    await collisions();
    console.log('full overlap and a dense three-card chain resolve past all cards, including a taller actual DOM card');

    const g = await grid.boundingBox();
    await page.mouse.move(g.x + g.width * .45, g.y + g.height * .53);
    await page.mouse.wheel(0, -110);
    await page.waitForFunction(() => parseInt(document.querySelector('.zoom-number').textContent) === 110);
    await paint();
    await drag('qa-move', 520, 300, collisions);
    const zoomed = (await positions())['qa-move'];
    assert.ok(Math.abs(zoomed[0] - full[0]) <= 1 && Math.abs(zoomed[1] - full[1]) <= 1,
      JSON.stringify({ zoomed, full }));
    await zoom.click();
    await paint();

    await drag('qa-move', 233, 327, collisions);
    assert.deepEqual((await positions())['qa-move'], [233, 327]);
    const after = await positions();
    const storageAfter = await storage();
    assert.notEqual(storageBefore['goosedesk.canvas.' + tree.length + ':' + tree + ':qa-move'],
      storageAfter['goosedesk.canvas.' + tree.length + ':' + tree + ':qa-move']);
    for (const id of ['qa-fixed-a', 'qa-fixed-b', 'qa-fixed-c']) {
      assert.deepEqual(after[id], targets[id]);
      const key = 'goosedesk.canvas.' + tree.length + ':' + tree + ':' + id;
      assert.equal(storageBefore[key], storageAfter[key]);
    }
    assert.deepEqual(await state(), before, 'tree relationships, comments and revision stay untouched');
    await page.reload();
    await start();
    await taller();
    assert.deepEqual(await positions(), after);
    await page.getByRole('button', { name: 'Комментарии: 1' }).click();
    await page.getByText('Збережений коментар', { exact: true }).waitFor();
    console.log('free movement does not snap, zoom gives the same world placement, reload restores it and opens the original comment');

    await setOffsets({ 'qa-move': [520 - original['qa-move'][0], 300 - original['qa-move'][1]] });
    await page.reload();
    await start();
    assert.deepEqual((await positions())['qa-move'], [520, 300], 'legacy overlaps are never rearranged at mount');
    await setNodes([fixture('qa-solo')]);
    await page.reload();
    await start();
    await drag('qa-solo', 150, 120);
    assert.deepEqual((await positions())['qa-solo'], [150, 120]);
    assert.deepEqual(errors, []);
    console.log('no load-time layout rewrite and a one-node map still drags normally');
  } finally {
    await browser.close();
  }
}
run().catch(error => { console.error(error); process.exitCode = 1; }).finally(() => app.kill());

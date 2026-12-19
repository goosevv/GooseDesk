// Exercise the actual WASM bundle against a disposable workspace.
const assert = require('node:assert/strict');
const { spawn } = require('node:child_process');
const { once } = require('node:events');
const { mkdirSync, mkdtempSync, rmSync } = require('node:fs');
const { tmpdir } = require('node:os');
const { join, resolve } = require('node:path');
const { chromium } = require(process.env.GOOSEDESK_TEST_PLAYWRIGHT || 'playwright');

const root = resolve(__dirname, '../../..');
const dir = mkdtempSync(join(tmpdir(), 'goosedesk-atlas-'));
const executable = process.env.GOOSEDESK_TEST_EXE
  || join(root, 'target/debug', process.platform === 'win32' ? 'goosedesk-server.exe' : 'goosedesk-server');
const output = process.env.GOOSEDESK_TEST_SCREENSHOTS;
const server = spawn(executable, [], {
  cwd: root,
  env: {
    ...process.env,
    GOOSEDESK_PORT: '0',
    GOOSEDESK_DB_PATH: join(dir, 'atlas.sqlite'),
    GOOSEDESK_WEB_DIR: process.env.GOOSEDESK_TEST_WEB || join(root, 'crates/ui/dist'),
    GOOSEDESK_SEED_DEMO: '0',
  },
  stdio: ['ignore', 'pipe', 'inherit'],
});
const node = (id, parent_id, title, status, kind = 'task') => ({
  id, parent_id, title, status, kind,
});
const fixture = {
  revision: 0,
  projects: [{
    id: 'project', title: 'Запуск сайта',
    trees: [{
      id: 'tree', title: 'План запуска',
      nodes: [
        node('root', null, 'Запуск сайта', 'todo', 'milestone'),
        node('build', 'root', 'Собрать лендинг', 'doing'),
        node('test', 'build', 'Проверить на iOS', 'todo'),
        node('content', 'root', 'Подготовить тексты', 'done'),
        node('icons', 'root', 'Подобрать иллюстрации', 'frozen'),
      ],
      links: [{ id: 'cross', source_id: 'content', target_id: 'test' }],
    }],
  }],
};

(async () => {
  let browser;
  try {
    const [line] = await once(server.stdout, 'data', { signal: AbortSignal.timeout(8000) });
    const url = String(line).match(/http:\/\/127\.0\.0\.1:\d+/)?.[0];
    assert.ok(url, String(line));
    const seed = await fetch(url + '/api/workspace', {
      method: 'PUT',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(fixture),
    });
    assert.ok(seed.ok, await seed.text());
    browser = await chromium.launch({
      executablePath: process.env.GOOSEDESK_TEST_CHROMIUM,
      headless: true,
    });
    if (output) mkdirSync(output, { recursive: true });
    for (const theme of ['dark', 'light']) {
      const page = await browser.newPage({ viewport: { width: 1366, height: 870 }, reducedMotion: 'reduce' });
      const errors = [];
      page.on('pageerror', err => errors.push(err.message));
      await page.addInitScript((theme) => {
        localStorage.setItem('goosedesk.lang', 'ru');
        localStorage.setItem('goosedesk.theme', theme);
      }, theme);
      await page.goto(url);
      await page.locator('.map-grid.canvas-ready').waitFor();
      assert.equal(await page.locator('.desk').getAttribute('data-theme'), theme);
      const card = id => page.locator('#canvas-node-' + id);
      const edge = (id, type = 'parent') =>
        page.locator(`.connection[data-edge-target="${id}"][data-edge-type="${type}"]`);
      const style = (el) => el.evaluate((element) => {
        const s = getComputedStyle(element);
        return { stroke: s.stroke, dash: s.strokeDasharray, width: s.strokeWidth, motion: s.animationName };
      });
      const original = await style(edge('test'));
      assert.equal(original.motion, 'none', 'reduced-motion baseline');
      await card('test').click();
      await page.waitForFunction(() => document.querySelectorAll('.atlas-route').length === 2);
      assert.ok((await edge('test').getAttribute('class')).includes('atlas-route'));
      assert.ok((await edge('build').getAttribute('class')).includes('atlas-route'));
      assert.ok(!(await edge('icons').getAttribute('class')).includes('atlas-route'));
      assert.ok(!(await edge('test', 'supplementary').getAttribute('class')).includes('atlas-route'));
      assert.equal(await card('test').evaluate(e => getComputedStyle(e).outlineStyle), 'none', 'pointer selection uses the contour, not the keyboard ring');
      const selected = await style(edge('test'));
      assert.equal(selected.stroke, original.stroke, 'route must retain its status color');
      assert.equal(selected.dash, original.dash, 'route must retain its dash pattern');
      assert.equal(selected.motion, original.motion, 'route must respect reduced motion');
      assert.ok(parseFloat(selected.width) > parseFloat(original.width), 'route thickens');
      assert.equal(await card('test').locator('strong svg path').count(), 0, 'unchecked icon');
      assert.equal(await card('content').locator('strong svg path').count(), 1, 'only completed tasks have a check');
      assert.equal(await page.locator('.sidebar button').filter({ hasText: 'Новый проект' }).count(), 1);
      assert.equal(await page.locator('.rail-heading button').count(), 0);

      await card('content').hover();
      const background = el => el.evaluate(e => getComputedStyle(e).backgroundColor);
      assert.notEqual(await background(card('content')), await background(card('test')), 'hover differs from selection');
      if (output) {
        await page.mouse.move(1095, 320);
        await page.screenshot({ path: join(output, 'atlas-routes-' + theme + '.png') });
      }
      await page.keyboard.press('Tab');
      await card('test').focus();
      assert.ok(await card('test').evaluate(e => e.matches(':focus-visible')), 'keyboard focus is visible');
      assert.equal(await card('test').evaluate(e => getComputedStyle(e).outlineStyle), 'solid');
      assert.equal(await card('test').evaluate(e => getComputedStyle(e).outlineOffset), '3px');
      assert.deepEqual(errors, [], theme + ' page errors');
      await page.close();
    }
    console.log('Atlas routes OK in dark and light: hierarchy, supplementary edges, status, reduced motion, focus, icons, single New Project.');
  } finally {
    if (browser) await browser.close();
    if (server.exitCode === null && server.signalCode === null) {
      const exited = once(server, 'exit');
      server.kill();
      await exited;
    }
    rmSync(dir, { recursive: true, force: true });
  }
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});

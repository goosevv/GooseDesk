// Shared by the private, bundled GooseDesk windows. No arbitrary target window,
// URLs, file paths or process actions can be sent using this command.
(() => {
  'use strict';
  const bar = document.querySelector('#popup-caption');
  const bridge = window.__TAURI_INTERNALS__;
  if (!bar || window !== window.top || typeof bridge?.invoke !== 'function'
    || window.__GOOSEDESK_UNIX_PROVIDER_REVIEW === true) return;
  const send = action => bridge.invoke('codex_popup_caption', {action});
  const words = {
    ru: ['Управление окном', 'Свернуть', 'Развернуть', 'Восстановить', 'Закрыть'],
    uk: ['Керування вікном', 'Згорнути', 'Розгорнути', 'Відновити', 'Закрити'],
    en: ['Window controls', 'Minimize', 'Maximize', 'Restore', 'Close']
  };
  const paths = {
    min: 'M3 8h10',
    max: 'M3.5 3.5h9v9h-9z',
    restore: 'M5.5 5V3.5h7v7H11 M3.5 5.5h7v7h-7z',
    close: 'm4 4 8 8m0-8-8 8'
  };
  // The exact Tailfork silhouette used in crates/ui/logo.svg, using currentColor
  // so contrast follows GooseDesk's selected theme, not the Windows theme.
  const mark = 'M3 22.2 13.3 17c1.5-5.1 5.2-8 10.8-8 7.6 0 12.1 4.7 12.1 12v13.3c0 4.5 2.4 6.7 6.5 6.7 3.1 0 5.1-1.3 7.6-4.5l6-7.6c.8-1 2-1.6 3.2-1.6H66a4 4 0 0 1 4 4v6a4 4 0 0 1-4 4h-6.2l-5.3 6.5H66a4 4 0 0 1 4 4v6a4 4 0 0 1-4 4H48.2c-17.4 0-28.1-9-28.1-23.3V25.2l-7.5-.1L3 22.2Zm17.5-5.5a2.1 2.1 0 1 0 4.2 0 2.1 2.1 0 0 0-4.2 0Z';
  const svg = (view, d) => {
    const ns = 'http://www.w3.org/2000/svg';
    const e = document.createElementNS(ns, 'svg'), p = document.createElementNS(ns, 'path');
    e.setAttribute('viewBox', view); e.setAttribute('aria-hidden', 'true');
    p.setAttribute('d', d); p.setAttribute('fill-rule', 'evenodd');
    e.append(p); return e;
  };
  const drag = document.createElement('div');
  drag.className = 'popup-caption-drag';
  const name = document.createElement('span');
  name.textContent = 'GooseDesk';
  const context = document.createElement('span');
  context.className = 'popup-caption-context';
  context.textContent = bar.dataset.captionContext || document.documentElement.dataset.reviewBrand || (document.querySelector('#form') ? '' : 'Codex');
  drag.append(svg('0 0 72 72', mark), name, context);
  const controls = document.createElement('div');
  controls.className = 'popup-window-controls'; controls.setAttribute('role', 'group');
  let maximized = false, pending = false, seq = 0, timer;
  function labels() {
    const w = words[document.documentElement.lang] || words.en;
    controls.setAttribute('aria-label',w[0]);
    for (const [i,k] of ['min','max','close'].entries()) {
      const b = controls.children[i], text = w[k==='min'?1:k==='close'?4:maximized?3:2];
      b.title = text; b.setAttribute('aria-label', text);
    }
    controls.children[1].querySelector('path').setAttribute('d', maximized ? paths.restore : paths.max);
  }
  function sync() {
    if (pending) return;
    const current = ++seq;
    send('status').then(value => {
      if (seq === current && typeof value === 'boolean') {maximized = value; labels();}
    }).catch(() => {});
  }
  async function activate(action) {
    if (pending) return;
    pending = true; ++seq;
    try {
      const value = await send(action);
      if (typeof value === 'boolean') {maximized = value; labels();}
    } catch { /* Native OS shortcuts are unaffected by a failed request. */ }
    finally {pending = false;}
  }
  for (const [key,action] of [['min','minimize'],['max','toggle_maximize'],['close','close']]) {
    const b = document.createElement('button');
    b.type = 'button'; b.dataset.caption = key;
    b.append(svg('0 0 16 16', paths[key]));
    b.addEventListener('click', () => activate(action));
    controls.append(b);
  }
  // Defer native dragging until the pointer actually moves. Starting Win32's
  // modal move loop on every press can consume the mouse-up of a double-click.
  let press = null;
  drag.addEventListener('pointerdown', e => {
    if (e.isPrimary && e.button === 0) press = {id:e.pointerId,x:e.clientX,y:e.clientY};
  });
  window.addEventListener('pointermove', e => {
    if (!press || press.id !== e.pointerId) return;
    if (!(e.buttons & 1)) {press = null; return;}
    if (Math.max(Math.abs(e.clientX - press.x), Math.abs(e.clientY - press.y)) >= 3) {
      press = null; activate('start_dragging');
    }
  });
  for (const type of ['pointerup','pointercancel','blur'])
    window.addEventListener(type, () => {press = null;});
  drag.addEventListener('dblclick', e => {
    if (e.button === 0) { e.preventDefault(); activate('toggle_maximize'); }
  });
  bar.append(drag,controls); labels(); bar.hidden = false;
  new MutationObserver(labels).observe(document.documentElement,{attributes:true,attributeFilter:['lang']});
  window.addEventListener('resize',() => { clearTimeout(timer); timer=setTimeout(sync,100); });
  window.addEventListener('focus',sync);
  sync();
})();

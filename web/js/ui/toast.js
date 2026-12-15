/* ── 通知：結果を短く知らせる。取り消せる操作には「元に戻す」を付ける（1-5） ── */
(function () {
  'use strict';
  const RO = window.RO;
  const { el, icon } = RO.util;
  const ICONS = { ok: 'fa-circle-check', warn: 'fa-triangle-exclamation', fail: 'fa-circle-xmark', info: 'fa-circle-info' };
  const MAX = 2;

  function show({ kind = 'info', text, action, ms }) {
    const box = document.getElementById('toasts');
    const t = el('div', { class: 'toast ' + kind, role: kind === 'fail' ? 'alert' : 'status' }, icon(ICONS[kind] || ICONS.info, 'lead'), el('span', { text }));
    if (action) {
      t.append(el('button', { type: 'button', onclick: () => { action.run(); t.remove(); } }, icon('fa-rotate-left'), action.label));
    }
    t.append(el('button', { type: 'button', title: '閉じる', 'aria-label': '閉じる', onclick: () => t.remove() }, icon('fa-xmark')));
    box.append(t);
    while (box.children.length > MAX) box.firstChild.remove();
    setTimeout(() => t.remove(), ms || (action ? 8000 : kind === 'fail' ? 9000 : 4500));
  }

  RO.bus.on('toast', show);
})();

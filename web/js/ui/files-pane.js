/* ── ファイル一覧：状態を文字つきで示し、件数つきの切り替えで絞り込む ── */
(function () {
  'use strict';
  const RO = window.RO;
  const S = RO.store;
  const { el, icon, clear, bytes } = RO.util;
  let root, list, chips, head;

  const FILTERS = [
    { id: 'all', label: 'すべて', test: () => true },
    { id: 'review', label: '要確認あり', test: (d) => S.reviewCount(d) > 0 },
    { id: 'failed', label: '失敗', test: (d) => d.status === 'failed' },
  ];

  function fileIcon(d) {
    if (d.ext === 'pdf') return 'fa-file-pdf';
    if (d.ext === 'tif' || d.ext === 'tiff') return 'fa-copy';
    return 'fa-file-image';
  }

  /** 状態の札（アイコン＋文字＋色） */
  function statusBadge(d) {
    switch (d.status) {
      case 'pending': return el('span', { class: 'badge', title: '右上のボタンで読み取ります' }, icon('fa-regular fa-circle'), '読み取り前');
      case 'queued': return el('span', { class: 'badge run' }, icon('fa-hourglass-start'), '待ち');
      case 'running': return el('span', { class: 'badge run' }, icon('fa-spinner fa-spin'), d.pageTotal > 1 ? d.pages.length + '/' + d.pageTotal + '頁' : '読み取り中');
      case 'done': return el('span', { class: 'badge ok' }, icon('fa-check'), '完了');
      case 'failed': return el('span', { class: 'badge fail' }, icon('fa-xmark'), '失敗');
      case 'cancelled': return el('span', { class: 'badge warn' }, icon('fa-stop'), '中止');
      default: return null;
    }
  }

  function row(d) {
    const review = S.reviewCount(d);
    const lines = d.pages.reduce((a, p) => a + p.lines.length, 0);
    const sub = [];
    sub.push(el('span', { text: bytes(d.size) }));
    if (d.pageTotal) sub.push(el('span', { text: d.pageTotal + ' 頁' }));
    if (d.pages.length) sub.push(el('span', { text: lines + ' 行' }));
    if (review) sub.push(el('span', { class: 'badge warn' }, icon('fa-triangle-exclamation'), '要確認 ' + review));
    if (d.isSample) sub.push(el('span', { class: 'badge sample' }, icon('fa-flask-vial'), 'サンプル'));
    if (d.error) sub.push(el('span', { class: 'err', text: d.error }));
    const li = el('li', {
      class: 'file-row' + (d.id === S.state.currentDocId ? ' is-current' : ''),
      tabindex: 0,
      'aria-current': d.id === S.state.currentDocId ? 'true' : null,
      dataset: { id: d.id },
      onclick: () => S.select(d.id),
      onkeydown: (e) => onKey(e, d),
      title: d.name,
    },
    icon(fileIcon(d), 'ficon'),
    el('span', { class: 'name', text: d.name }),
    el('span', { style: 'display:flex;gap:2px;align-items:center' }, statusBadge(d),
      el('button', { type: 'button', class: 'icon-btn small', title: 'このファイルの操作', 'aria-label': d.name + ' の操作', onclick: (e) => { e.stopPropagation(); openMenu(e.currentTarget, d); } }, icon('fa-ellipsis-vertical'))),
    el('div', { class: 'sub' }, ...sub));
    return li;
  }

  function onKey(e, d) {
    const rows = RO.util.$$('.file-row', list);
    const i = rows.findIndex((r) => r.dataset.id === d.id);
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      const n = rows[i + (e.key === 'ArrowDown' ? 1 : -1)];
      if (n) { S.select(n.dataset.id); focusRow(n.dataset.id); }
    } else if (e.key === 'Delete') {
      removeWithUndo([d.id]);
    } else if (e.key === 'Enter') {
      S.select(d.id);
    }
  }

  function focusRow(id) {
    requestAnimationFrame(() => { const r = list.querySelector('[data-id="' + id + '"]'); if (r) r.focus(); });
  }

  function removeWithUndo(ids) {
    const removed = S.removeDocs(ids);
    if (!removed.length) return;
    RO.bus.emit('toast', { kind: 'ok', text: removed.length === 1 ? '「' + removed[0].doc.name + '」を一覧から外しました' : removed.length + ' 件を一覧から外しました', action: { label: '元に戻す', run: () => S.restoreDocs(removed) } });
  }

  function openMenu(anchor, d) {
    const menu = document.getElementById('file-menu');
    clear(menu);
    const running = S.state.job && S.state.job.active;
    menu.append(
      el('button', { type: 'button', disabled: running || d.status === 'pending', title: running ? '読み取り中は使えません' : '', onclick: () => { menu.hidden = true; RO.retryDocs([d]); } }, icon('fa-rotate-right'), 'もう一度読み取る（いまの設定で）'),
      el('div', { class: 'menu-sep' }),
      el('button', { type: 'button', class: 'danger', disabled: running && ['queued', 'running'].includes(d.status), title: '読み取り中のファイルは外せません', onclick: () => { menu.hidden = true; removeWithUndo([d.id]); } }, icon('fa-xmark'), '一覧から外す', el('span', { class: 'hint', text: 'Delete' })),
      el('button', { type: 'button', class: 'danger', disabled: running, onclick: () => { menu.hidden = true; removeWithUndo(S.docs().map((x) => x.id)); } }, icon('fa-trash-can'), 'すべて外す'),
    );
    const r = anchor.getBoundingClientRect();
    menu.style.top = r.bottom + 4 + 'px';
    menu.style.left = Math.min(r.left, window.innerWidth - 260) + 'px';
    menu.style.right = 'auto';
    menu.hidden = false;
  }

  function render() {
    const docs = S.docs();
    clear(head).append(icon('fa-folder-open'), el('span', { class: 'grow', text: 'ファイル ' + docs.length + ' 件' }),
      el('button', { type: 'button', class: 'icon-btn small', title: '一覧を閉じる', 'aria-label': '一覧を閉じる', onclick: () => S.setUi('filesOpen', false) }, icon('fa-angles-left')));
    clear(chips);
    chips.hidden = docs.length < 2;
    for (const f of FILTERS) {
      const n = docs.filter(f.test).length;
      chips.append(el('button', { type: 'button', class: 'chip' + (S.state.filter === f.id ? ' is-on' : ''), 'aria-pressed': String(S.state.filter === f.id), onclick: () => S.setFilter(f.id) }, f.label + ' ' + n));
    }
    const filter = FILTERS.find((f) => f.id === S.state.filter) || FILTERS[0];
    const shown = docs.filter(filter.test);
    clear(list);
    if (!shown.length) list.append(el('li', { class: 'panel-note', text: '「' + filter.label + '」に当てはまるファイルはありません。' }));
    for (const d of shown) list.append(row(d));
  }

  function init() {
    root = document.getElementById('files-pane');
    root.append(
      head = el('div', { class: 'pane-bar' }),
      chips = el('div', { class: 'chips', style: 'padding:8px' }),
      el('div', { class: 'pane-scroll' }, list = el('ul', { class: 'file-list', 'aria-label': 'ファイル一覧' })),
      el('div', { class: 'pane-foot' }, el('div', { class: 'dropzone', role: 'button', tabindex: 0, onclick: RO.intake.openPicker, onkeydown: (e) => { if (e.key === 'Enter') RO.intake.openPicker(); } },
        icon('fa-plus'), ' 追加：ドロップ・', el('kbd', { text: 'Ctrl+V' }), '・クリック')),
    );
    ['docs:changed', 'doc:updated', 'selection:changed', 'filter:changed', 'line:edited', 'settings:changed', 'docs:refresh'].forEach((ev) => RO.bus.on(ev, render));
    render();
  }

  RO.filesPane = { init, removeWithUndo };
})();

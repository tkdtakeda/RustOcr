/* ── 取扱説明書：開いたままでも後ろの画面を操作できる。章は登録簿から作り、前回の章を覚える ── */
(function () {
  'use strict';
  const RO = window.RO;
  const { el, icon, clear, fold } = RO.util;
  const KEY = 'rust-ocr.help.v1';
  let modal, toc, chapter, search, current;

  function chapters() {
    const q = fold(search ? search.value.trim() : '');
    const all = RO.helpChapters.list();
    if (!q) return all;
    return all.filter((c) => fold(c.title + ' ' + c.render().textContent).includes(q));
  }

  function renderToc() {
    clear(toc).append(search);
    let group = null;
    for (const c of chapters()) {
      if (c.group !== group) { group = c.group; toc.append(el('div', { class: 'toc-group', text: group })); }
      toc.append(el('button', { type: 'button', class: c.id === current ? 'is-on' : '', onclick: () => show(c.id) }, c.title));
    }
    if (!chapters().length) toc.append(el('div', { class: 'toc-group', text: '見つかりませんでした' }));
  }

  function show(id) {
    const list = RO.helpChapters.list();
    const c = RO.helpChapters.get(id) || list[0];
    current = c.id;
    try { localStorage.setItem(KEY, c.id); } catch (_) { /* 保存できなくても表示は続ける */ }
    const i = list.indexOf(c);
    clear(chapter).append(el('h2', { text: c.title }), c.render(),
      el('div', { class: 'pager' },
        list[i - 1] ? el('button', { type: 'button', class: 'btn small', onclick: () => show(list[i - 1].id) }, icon('fa-chevron-left'), list[i - 1].title) : el('span'),
        list[i + 1] ? el('button', { type: 'button', class: 'btn small', onclick: () => show(list[i + 1].id) }, list[i + 1].title, icon('fa-chevron-right')) : el('span')));
    chapter.scrollTop = 0;
    renderToc();
  }

  function open(id) {
    modal.hidden = false;
    let saved = null;
    try { saved = localStorage.getItem(KEY); } catch (_) { /* なし */ }
    show(id || current || saved || 'quick');
  }

  function close() { modal.hidden = true; }

  function init() {
    modal = document.getElementById('help');
    search = el('input', { type: 'search', placeholder: '言葉で探す', 'aria-label': '取扱説明書を言葉で探す', oninput: renderToc });
    modal.append(
      el('div', { class: 'modal-head' }, icon('fa-book'), el('span', { class: 'title', text: '取扱説明書' }),
        el('button', { type: 'button', class: 'icon-btn', title: '閉じる（Esc）', 'aria-label': '閉じる', onclick: close }, icon('fa-xmark'))),
      el('div', { class: 'modal-body' }, toc = el('nav', { class: 'toc', 'aria-label': '目次' }), chapter = el('article', { class: 'chapter' })));
    modal.addEventListener('keydown', (e) => { if (e.key === 'Escape') close(); });
    document.addEventListener('keydown', (e) => { if (e.key === 'F1') { e.preventDefault(); modal.hidden ? open() : close(); } });
  }

  RO.help = { init, open, close, toggle: () => (modal.hidden ? open() : close()) };
})();

/* ── アイコン列：作業の順（ファイル → 設定 → 履歴）に並べ、押すと脇のパネルを開く（基本設計 3）
   パネルは RO.panels に登録したものが並ぶ。 ── */
(function () {
  'use strict';
  const RO = window.RO;
  const S = RO.store;
  const { el, icon, clear } = RO.util;
  let rail, side, title, body, closeBtn, filesBtn;

  /** 利用者が選んだ開閉（未選択なら、2 件以上で開く）。 */
  function filesWanted() {
    const v = S.state.ui.filesOpen;
    return v === null ? S.docs().length > 1 : v; // 1 件だけなら閉じて始める
  }

  /** 実際に出すか：脇のパネルを開いている間は、画像と文字の幅を守るため一時的にたたむ（1-1）。 */
  function filesOpen() {
    return filesWanted() && !S.state.ui.panel;
  }

  function renderRail() {
    clear(rail);
    filesBtn = el('button', { type: 'button', class: 'icon-btn' + (filesOpen() ? ' is-on' : ''), title: 'ファイル一覧（' + S.docs().length + ' 件）', 'aria-label': 'ファイル一覧', 'aria-pressed': String(filesOpen()), onclick: () => { if (S.state.ui.panel && filesWanted()) { S.setUi('panel', null); return; } S.setUi('filesOpen', !filesWanted()); } }, icon('fa-folder-open'));
    if (S.state.ui.panel && filesWanted()) filesBtn.title += '：パネルを開いている間はたたんでいます。押すとパネルを閉じて一覧を出します';
    const review = S.docs().filter((d) => d.status === 'failed').length;
    if (review) filesBtn.append(el('span', { class: 'dot', text: review, title: '失敗 ' + review + ' 件' }));
    rail.append(filesBtn, el('div', { class: 'rail-sep' }));
    const panels = RO.panels.list();
    for (const p of panels.filter((x) => !x.bottom)) rail.append(panelButton(p));
    rail.append(el('div', { class: 'rail-spacer' }));
    for (const p of panels.filter((x) => x.bottom)) rail.append(panelButton(p));
    rail.append(el('button', { type: 'button', class: 'icon-btn', title: '取扱説明書（F1）', 'aria-label': '取扱説明書', onclick: () => RO.help.toggle() }, icon('fa-circle-question')));
  }

  function panelButton(p) {
    const on = S.state.ui.panel === p.id;
    const b = el('button', { type: 'button', class: 'icon-btn' + (on ? ' is-on' : ''), title: p.label, 'aria-label': p.label, 'aria-pressed': String(on), onclick: () => S.setUi('panel', on ? null : p.id) }, icon(p.icon));
    const badge = p.badge && p.badge();
    if (badge) b.append(el('span', { class: 'dot', text: badge }));
    return b;
  }

  function renderPanel() {
    const p = RO.panels.get(S.state.ui.panel);
    side.hidden = !p;
    if (!p) return;
    clear(title).append(icon(p.icon), el('span', { text: p.label }));
    const scroll = body.scrollTop;
    clear(body);
    p.render(body);
    body.scrollTop = scroll;
  }

  function renderFiles() {
    document.getElementById('files-pane').hidden = !filesOpen();
  }

  function init() {
    rail = document.getElementById('rail');
    side = document.getElementById('side-panel');
    title = document.getElementById('side-title');
    body = document.getElementById('side-body');
    closeBtn = document.getElementById('side-close');
    closeBtn.addEventListener('click', () => S.setUi('panel', null));
    RO.bus.on('ui:changed', () => { renderRail(); renderPanel(); renderFiles(); });
    RO.bus.on('docs:changed', () => { renderRail(); renderFiles(); if (S.state.ui.panel === 'samples') renderPanel(); });
    RO.bus.on('doc:updated', renderRail);
    RO.bus.on('history:changed', () => { if (S.state.ui.panel === 'history') renderPanel(); renderRail(); });
    RO.bus.on('settings:changed', () => { renderRail(); });
    // パネル内の入力：選んだら全選択、Enter で次の欄へ、Shift+Enter で前へ（基本設計 6）
    side.addEventListener('focusin', (e) => { if (e.target.select && (e.target.type === 'number' || e.target.type === 'text')) e.target.select(); });
    side.addEventListener('keydown', (e) => {
      if (e.key !== 'Enter' || e.isComposing || !e.target.matches('input, select')) return;
      if (e.target.type === 'checkbox') return;
      e.preventDefault();
      const all = RO.util.$$('input, select, button', side).filter((x) => !x.disabled && x.offsetParent);
      const i = all.indexOf(e.target);
      const next = all[i + (e.shiftKey ? -1 : 1)];
      if (next) next.focus();
    });
    renderRail();
    renderPanel();
    renderFiles();
  }

  RO.rail = { init, filesOpen };
})();

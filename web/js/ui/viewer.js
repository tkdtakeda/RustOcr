/* ── 画像の表示：元の画像に、読み取った行の枠を重ねる。行の一覧と選択・ホバーを同期する ── */
(function () {
  'use strict';
  const RO = window.RO;
  const S = RO.store;
  const { el, icon, clear } = RO.util;
  const SVG = 'http://www.w3.org/2000/svg';
  const ZOOMS = [0.5, 0.75, 1, 1.5, 2, 3, 4];

  let bar, stage, zoom = 1; // 1 ＝ 画面に合わせる

  function pageTitle(d) {
    const total = d.pageTotal || (d.pages.length || 1);
    if (total <= 1) return null;
    const cur = S.state.currentPage;
    const has = (i) => i >= 0 && i < total;
    return el('span', { style: 'display:inline-flex;gap:2px;align-items:center' },
      el('button', { type: 'button', class: 'icon-btn small', title: '前のページ（PageUp）', disabled: !has(cur - 1), onclick: () => S.selectPage(cur - 1) }, icon('fa-chevron-left')),
      el('span', { text: (cur + 1) + ' / ' + total + ' 頁' }),
      el('button', { type: 'button', class: 'icon-btn small', title: '次のページ（PageDown）', disabled: !has(cur + 1), onclick: () => S.selectPage(cur + 1) }, icon('fa-chevron-right')));
  }

  const TURN_WORD = { 90: '右に 90°', 180: '180°', 270: '左に 90°' };

  /** 向きを直したことの表示（直していなければ出さない） */
  function rotationBadge(page) {
    if (!page.rotation) return null;
    const auto = page.rotationOrigin === 'auto';
    const conf = page.orientationConfidence ? '（確からしさ ' + Math.round(page.orientationConfidence * 100) + '%）' : '';
    return el('span', { class: 'badge info', title: (auto ? '横向き・逆さまのページを自動で' + TURN_WORD[page.rotation] + '回してから読みました' + conf : '指定の向きで読みました') + '。違うときは右の回転ボタンで読み直せます' },
      icon('fa-rotate'), el('span', {}, auto ? el('span', { class: 'when-wide', text: '自動で' }) : null, TURN_WORD[page.rotation]));
  }

  /** 傾きを直したこと（押すと「傾き補正なし」で読み直す）／このページだけ外したこと（押すと直して読み直す） */
  function skewBadge(d, page) {
    const state = page.deskewState;
    if (state !== 'corrected' && state !== 'disabled') return null;
    const busy = S.state.job && S.state.job.active;
    const on = state === 'corrected';
    const angle = Math.abs(page.skew || 0).toFixed(1) + '°';
    return el('button', {
      type: 'button', class: 'badge ' + (on ? 'info' : ''), disabled: !!busy,
      title: busy ? '読み取り中は使えません。終わってから押してください'
        : on ? 'ページが ' + angle + ' 傾いていたので、まっすぐにしてから読みました。押すと、傾きを直さずに読み直します'
          : 'このページは傾きを直さずに読みました。押すと、傾きを直して読み直します',
      onclick: () => RO.jobRunner.rereadPage(d.id, page.index, on
        ? { rotation: page.rotation, deskew: false, label: '傾きを直さずに読み直しました' }
        : { rotation: page.rotation, deskew: true, label: '傾きを直して読み直しました' }),
    }, icon('fa-ruler-horizontal'), el('span', {}, on ? '傾き ' + angle : '傾き補正なし', on ? el('span', { class: 'when-wide', text: ' を補正' }) : null));
  }

  /** 左右に 90° 回して、このページだけ読み直すボタン */
  function rotateButtons(d, page) {
    const busy = S.state.job && S.state.job.active;
    const reason = page.source === 'pdf-text' ? 'PDF の文字データをそのまま使っているので、回す必要はありません'
      : busy ? '読み取り中は使えません。終わってから押してください' : '';
    const btn = (delta, iconName, word) => el('button', {
      type: 'button', class: 'icon-btn small', disabled: !!reason,
      title: reason || word + 'に 90° 回して、このページを読み直す（' + (delta > 0 ? ']' : '[') + '）',
      'aria-label': word + 'に回して読み直す',
      onclick: () => RO.jobRunner.rereadPage(d.id, page.index, { rotation: (page.rotation || 0) + delta, deskew: page.deskewState !== 'disabled' }),
    }, icon(iconName));
    return [btn(-90, 'fa-rotate-left', '左'), btn(90, 'fa-rotate-right', '右')];
  }

  function renderBar(d, page) {
    clear(bar);
    if (!d) return;
    bar.append(icon(d.ext === 'pdf' ? 'fa-file-pdf' : 'fa-image'), el('span', { class: 'grow doc-name', text: d.name, title: d.name }));
    const nav = pageTitle(d);
    if (nav) bar.append(nav);
    if (page) {
      const size = '画像 ' + page.width + '×' + page.height + ' px';
      bar.append(el('span', { class: 'badge ' + (page.source === 'pdf-text' ? 'info' : ''), title: (page.source === 'pdf-text' ? 'PDF に入っていた文字をそのまま使いました（OCR はしていません）' : '読み取りにかかった時間') + '・' + size },
        icon(page.source === 'pdf-text' ? 'fa-file-lines' : 'fa-stopwatch'),
        el('span', { class: 'when-wide', text: page.source === 'pdf-text' ? 'PDF の文字' : 'OCR ' + (page.elapsedMs / 1000).toFixed(1) + ' 秒' })));
      const sb = skewBadge(d, page);
      if (sb) bar.append(sb);
      const rb = rotationBadge(page);
      if (rb) bar.append(rb);
      bar.append(...rotateButtons(d, page), el('span', { class: 'bar-sep', 'aria-hidden': 'true' }));
    }
    bar.append(
      el('button', { type: 'button', class: 'icon-btn small' + (S.state.ui.showBoxes ? ' is-on' : ''), title: S.state.ui.showBoxes ? '枠を隠す（選んだ行の枠だけ出す）' : '枠を出す', 'aria-pressed': String(S.state.ui.showBoxes), onclick: () => S.setUi('showBoxes', !S.state.ui.showBoxes) }, icon('fa-draw-polygon')),
      el('button', { type: 'button', class: 'icon-btn small', title: '縮小（Ctrl+ホイール）', onclick: () => setZoom(-1) }, icon('fa-magnifying-glass-minus')),
      el('button', { type: 'button', class: 'btn small', title: '画面に合わせる', onclick: () => setZoom(0) }, zoom === 1 ? '全体' : Math.round(zoom * 100) + '%'),
      el('button', { type: 'button', class: 'icon-btn small', title: '拡大（Ctrl+ホイール）', onclick: () => setZoom(1) }, icon('fa-magnifying-glass-plus')));
  }

  function setZoom(dir) {
    if (dir === 0) zoom = 1;
    else {
      const i = ZOOMS.findIndex((z) => z >= zoom - 1e-6);
      zoom = ZOOMS[Math.max(0, Math.min(ZOOMS.length - 1, (i < 0 ? ZOOMS.length - 1 : i) + dir))];
    }
    render();
  }

  function message(big, lines, extra) {
    return el('div', { class: 'viewer-message' }, icon(big, 'big'), ...lines.map((t) => el('div', { text: t })), extra || null);
  }

  /** 画面に合わせた大きさ × 拡大率 */
  function fitSize(w, h) {
    const pad = 32;
    const sw = Math.max(100, stage.clientWidth - pad);
    const sh = Math.max(100, stage.clientHeight - pad);
    const r = Math.min(sw / w, sh / h);
    return { w: Math.round(w * r * zoom), h: Math.round(h * r * zoom) };
  }

  function pageView(page) {
    const size = fitSize(page.width, page.height);
    const wrap = el('div', { class: 'page-wrap' + (S.state.ui.showBoxes ? '' : ' hide-boxes'), style: 'width:' + size.w + 'px;height:' + size.h + 'px' });
    wrap.append(el('img', { src: page.imageUrl, alt: 'ページ ' + (page.index + 1) + ' の画像', draggable: 'false' }));
    const svg = document.createElementNS(SVG, 'svg');
    svg.setAttribute('viewBox', '0 0 ' + page.width + ' ' + page.height);
    svg.setAttribute('preserveAspectRatio', 'none');
    page.lines.forEach((l, i) => {
      const poly = document.createElementNS(SVG, 'polygon');
      poly.setAttribute('points', l.quad.map((p) => p[0] + ',' + p[1]).join(' '));
      poly.setAttribute('class', 'box' + (S.needsReview(l) ? ' is-warn' : '') + (i === S.state.currentLine ? ' is-current' : ''));
      poly.dataset.index = i;
      const t = document.createElementNS(SVG, 'title');
      t.textContent = l.text + '（確からしさ ' + Math.round(l.score * 100) + '%）';
      poly.append(t);
      svg.append(poly);
    });
    svg.addEventListener('click', (e) => { const i = e.target.dataset && e.target.dataset.index; if (i !== undefined) S.selectLine(Number(i), 'viewer'); });
    svg.addEventListener('mouseover', (e) => { const i = e.target.dataset && e.target.dataset.index; if (i !== undefined) RO.bus.emit('line:hover', { line: Number(i), origin: 'viewer' }); });
    svg.addEventListener('mouseleave', () => RO.bus.emit('line:hover', { line: -1, origin: 'viewer' }));
    wrap.append(svg);
    if (page.rereading) {
      wrap.append(el('div', { class: 'page-busy', role: 'status' }, el('span', {}, icon('fa-spinner fa-spin'), '向きを変えて読み直しています…')));
    }
    return wrap;
  }

  function render() {
    const d = S.currentDoc();
    const page = S.currentPageData();
    renderBar(d, page);
    clear(stage);
    if (!d) return;
    if (page) {
      stage.append(pageView(page));
      return;
    }
    // 結果がまだ無いときの状態ごとの表示（1-17）
    const job = S.state.job;
    switch (d.status) {
      case 'pending':
        if (d.localUrl) {
          stage.append(el('div', { style: 'display:grid;gap:12px;justify-items:center;max-height:100%' },
            el('img', { src: d.localUrl, alt: d.name, style: 'max-width:100%;max-height:calc(100% - 40px);box-shadow:var(--shadow-s);object-fit:contain' }),
            el('span', { class: 'badge' }, icon('fa-circle-info'), 'まだ読み取っていません。右上のボタンで読み取ります')));
        } else {
          stage.append(message('fa-file-circle-question', ['まだ読み取っていません。', 'PDF・TIFF は読み取ると、ここにページの画像が出ます。']));
        }
        break;
      case 'queued': {
        const ahead = job && job.snapshot ? job.snapshot.files.slice(0, d.fileIndex).filter((f) => f.status === 'waiting' || f.status === 'running').length : 0;
        stage.append(message('fa-hourglass-start', ['読み取りの順番を待っています。', ahead ? '前に ' + ahead + ' 件あります。' : 'まもなく始まります。']));
        break;
      }
      case 'running':
        stage.append(message('fa-spinner fa-spin', ['読み取っています…', d.pageTotal > 1 ? d.pages.length + ' / ' + d.pageTotal + ' ページ完了。終わったページから表示します。' : '']));
        break;
      case 'failed':
        stage.append(message('fa-circle-xmark', ['読み取れませんでした。', d.error || ''],
          el('div', { style: 'margin-top:12px' }, el('button', { type: 'button', class: 'btn', disabled: !!(job && job.active), onclick: () => RO.retryDocs([d]) }, icon('fa-rotate-right'), 'もう一度読み取る'))));
        break;
      case 'cancelled':
        stage.append(message('fa-stop', ['読み取りを中止しました。'], el('div', { style: 'margin-top:12px' }, el('button', { type: 'button', class: 'btn', onclick: () => RO.retryDocs([d]) }, icon('fa-rotate-right'), 'もう一度読み取る'))));
        break;
      default:
        stage.append(message('fa-file-circle-question', ['このページの結果はありません。']));
    }
  }

  /** 行が選ばれたら、その枠を強調し、拡大中なら見える位置へ動かす */
  function highlight({ line }) {
    for (const p of RO.util.$$('.box', stage)) p.classList.toggle('is-current', Number(p.dataset.index) === line);
    const cur = stage.querySelector('.box.is-current');
    if (cur && zoom > 1) {
      const r = cur.getBoundingClientRect();
      const s = stage.getBoundingClientRect();
      if (r.top < s.top || r.bottom > s.bottom || r.left < s.left || r.right > s.right) {
        stage.scrollBy({ top: r.top - s.top - s.height / 3, left: r.left - s.left - s.width / 4, behavior: 'smooth' });
      }
    }
  }

  function hover({ line, origin }) {
    if (origin === 'viewer') return;
    for (const p of RO.util.$$('.box', stage)) p.classList.toggle('is-hover', Number(p.dataset.index) === line);
  }

  function init() {
    const pane = document.getElementById('viewer-pane');
    pane.append(bar = el('div', { class: 'pane-bar' }), stage = el('div', { class: 'viewer-stage', tabindex: -1 }));
    stage.addEventListener('wheel', (e) => {
      if (!e.ctrlKey) return;
      e.preventDefault();
      setZoom(e.deltaY < 0 ? 1 : -1);
    }, { passive: false });
    let lastId = null;
    RO.bus.on('selection:changed', () => { const id = S.state.currentDocId; if (id !== lastId) { zoom = 1; lastId = id; } render(); });
    RO.bus.on('doc:updated', (d) => { if (d.id === S.state.currentDocId) render(); });
    ['docs:changed', 'ui:changed', 'line:edited', 'settings:changed', 'docs:refresh'].forEach((ev) => RO.bus.on(ev, render));
    RO.bus.on('line:selected', highlight);
    RO.bus.on('line:hover', hover);
    window.addEventListener('resize', () => { clearTimeout(init.t); init.t = setTimeout(render, 120); });
    // 読み取りの開始・終了で、回転ボタンの使える／使えないを切り替える
    let wasActive = false;
    RO.bus.on('job:changed', (job) => {
      const active = !!(job && job.active);
      if (active !== wasActive) { wasActive = active; renderBar(S.currentDoc(), S.currentPageData()); }
    });
    // [ ] で左右に回して読み直す（入力欄にいるときは効かない）
    document.addEventListener('keydown', (e) => {
      if ((e.key !== '[' && e.key !== ']') || e.ctrlKey || e.altKey || e.metaKey) return;
      if (e.target.closest && e.target.closest('input, textarea, select, [contenteditable="true"]')) return;
      const d = S.currentDoc();
      const page = S.currentPageData();
      if (!d || !page || page.source === 'pdf-text' || (S.state.job && S.state.job.active)) return;
      e.preventDefault();
      RO.jobRunner.rereadPage(d.id, page.index, { rotation: (page.rotation || 0) + (e.key === ']' ? 90 : -90), deskew: page.deskewState !== 'disabled' });
    });
    render();
  }

  RO.viewer = { init };
})();

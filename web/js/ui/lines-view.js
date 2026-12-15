/* ── 読み取った文字：行ごとに確かめて、その場で直す。全文表示にも切り替えられる ──
   キーボード：↑↓ 行の移動 ／ Enter 直す ／ 直している間の Enter 確定して次の行へ・Shift+Enter 前の行へ
               Esc やめる ／ Space 確認済みにする ／ F8 次の要確認へ */
(function () {
  'use strict';
  const RO = window.RO;
  const S = RO.store;
  const { el, icon, clear, flash } = RO.util;

  let bar, body, help, editing = null;

  const pageOf = () => S.currentPageData();

  function tags(l, i, doc, page) {
    const t = [];
    if (l.source === 'pdf-text') t.push(el('span', { class: 'badge info', title: 'PDF に入っていた文字（OCR していない）' }, icon('fa-file-lines'), 'PDF の文字'));
    if (l.edited) {
      t.push(el('span', { class: 'badge info', title: '元の読み取り：' + l.orig }, icon('fa-pen'), '修正済み'));
      t.push(el('button', { type: 'button', class: 'icon-btn small', title: '元の読み取り「' + l.orig + '」に戻す', 'aria-label': '元に戻す', onclick: (e) => { e.stopPropagation(); revert(doc, page, i); } }, icon('fa-rotate-left')));
    } else if (S.needsReview(l)) {
      t.push(el('button', { type: 'button', class: 'badge warn', title: '確からしさ ' + Math.round(l.score * 100) + '%（基準 ' + S.state.settings.reviewThreshold + '% 未満）。正しければ Space で確認済みにします', onclick: (e) => { e.stopPropagation(); S.selectLine(i, 'list'); confirmLine(i); } },
        icon('fa-triangle-exclamation'), '要確認 ' + Math.round(l.score * 100) + '%'));
    } else if (l.reviewed && l.source === 'ocr' && l.score * 100 < S.state.settings.reviewThreshold) {
      t.push(el('span', { class: 'badge ok' }, icon('fa-check'), '確認済み'));
    }
    return t;
  }

  function lineRow(l, i, doc, page, prevRow) {
    const li = el('li', {
      class: 'line' + (S.needsReview(l) ? ' is-warn' : '') + (i === S.state.currentLine ? ' is-current' : '') + (i > 0 && l.row !== prevRow ? ' row-start' : ''),
      dataset: { index: i },
      onclick: () => S.selectLine(i, 'list'),
      ondblclick: () => startEdit(i),
      onmouseenter: () => RO.bus.emit('line:hover', { line: i, origin: 'list' }),
      onmouseleave: () => RO.bus.emit('line:hover', { line: -1, origin: 'list' }),
    }, el('span', { class: 'no', text: i + 1 }), el('span', { class: 'tx', text: l.text }), el('span', { class: 'tags' }, ...tags(l, i, doc, page)));
    return li;
  }

  function stateMessage(d) {
    const msg = {
      pending: ['fa-circle-info', 'まだ読み取っていません。右上の「読み取る」を押すと、ここに文字が出ます。'],
      queued: ['fa-hourglass-start', '読み取りの順番を待っています。'],
      running: ['fa-spinner fa-spin', '読み取っています。終わったページから表示します。'],
      failed: ['fa-circle-xmark', '読み取れませんでした：' + (d.error || '')],
      cancelled: ['fa-stop', '読み取りを中止しました。'],
    }[d.status] || ['fa-circle-info', 'このページの結果はありません。'];
    return el('div', { class: 'panel-note' }, icon(msg[0]), ' ', msg[1]);
  }

  function renderBar(d, page) {
    clear(bar);
    const n = page ? page.lines.length : 0;
    const review = d ? S.reviewCount(d) : 0;
    bar.append(icon('fa-align-left'), el('span', { class: 'grow', title: page ? '読み取った文字 ' + n + ' 行' : '' },
      el('span', { class: 'when-wide', text: '読み取った文字 ' }), page ? n + ' 行' : ''));
    if (review) bar.append(el('button', { type: 'button', class: 'badge warn', title: '次の要確認の行へ（F8）', onclick: nextReview }, icon('fa-triangle-exclamation'), '要確認 ' + review + ' 行'));
    else if (d && d.pages.length) bar.append(el('span', { class: 'badge ok' }, icon('fa-check'), '要確認なし'));
    const mode = S.state.ui.textMode;
    bar.append(el('div', { class: 'seg', role: 'group', 'aria-label': '表示のしかた' },
      el('button', { type: 'button', class: mode === 'lines' ? 'is-on' : '', 'aria-pressed': String(mode === 'lines'), onclick: () => S.setUi('textMode', 'lines') }, '行ごと'),
      el('button', { type: 'button', class: mode === 'full' ? 'is-on' : '', 'aria-pressed': String(mode === 'full'), onclick: () => S.setUi('textMode', 'full') }, '全文')));
    bar.append(el('button', { type: 'button', class: 'btn small', disabled: !(d && d.pages.length), title: d && d.pages.length ? 'このファイルの文字をコピー' : 'まだ結果がありません',
      onclick: () => RO.exportDocs('clipboard', [d]) }, icon('fa-copy'), 'コピー'));
  }

  function render() {
    const d = S.currentDoc();
    const page = pageOf();
    editing = null;
    renderBar(d, page);
    clear(body);
    help.hidden = S.state.ui.textMode !== 'lines' || !page;
    if (!d) return;
    if (S.state.ui.textMode === 'full') {
      if (!d.pages.length) return body.append(stateMessage(d));
      body.append(el('pre', { class: 'fulltext', tabindex: 0, 'aria-label': '全文' }, RO.text.textOf(d)),
        el('p', { class: 'panel-note', text: '全文は確認用です。直すときは「行ごと」に切り替えてください。区切り方は「読み取り設定 > 出力のまとめ方」で変えられます。' }));
      return;
    }
    if (!page) return body.append(stateMessage(d));
    if (!page.lines.length) {
      return body.append(el('div', { class: 'panel-note' }, icon('fa-circle-info'), ' このページでは文字が見つかりませんでした。字が小さい・薄い場合は「読み取り設定」で「精度優先」にして、もう一度読み取ってください。'));
    }
    if (d.pageTotal > 1) body.append(el('div', { class: 'page-head' }, (page.index + 1) + ' / ' + d.pageTotal + ' ページ', el('span', { text: page.source === 'pdf-text' ? 'PDF の文字' : 'OCR' })));
    const ul = el('ul', { class: 'lines', tabindex: 0, 'aria-label': '読み取った行', onkeydown: onKey });
    let prev = null;
    page.lines.forEach((l, i) => { ul.append(lineRow(l, i, d, page, prev)); prev = l.row; });
    body.append(ul);
  }

  function rowEl(i) { return body.querySelector('.line[data-index="' + i + '"]'); }

  function updateRow(i) {
    const d = S.currentDoc();
    const page = pageOf();
    const old = rowEl(i);
    if (!old || !page) return render();
    const prevRow = i > 0 ? page.lines[i - 1].row : null;
    const fresh = lineRow(page.lines[i], i, d, page, prevRow);
    old.replaceWith(fresh);
    renderBar(d, page);
    return fresh;
  }

  function onSelected({ line, origin }) {
    for (const r of RO.util.$$('.line', body)) r.classList.toggle('is-current', Number(r.dataset.index) === line);
    const r = rowEl(line);
    if (r) {
      r.scrollIntoView({ block: 'nearest' });
      if (origin === 'viewer') flash(r);
    }
  }

  function onHover({ line, origin }) {
    if (origin === 'list') return;
    for (const r of RO.util.$$('.line', body)) r.classList.toggle('is-hover', Number(r.dataset.index) === line);
    const r = rowEl(line);
    if (r) r.scrollIntoView({ block: 'nearest' });
  }

  // ── 直す ──
  function startEdit(i) {
    const page = pageOf();
    if (!page || !page.lines[i]) return;
    S.selectLine(i, 'list');
    const r = rowEl(i);
    if (!r) return;
    const tx = r.querySelector('.tx');
    const input = el('input', { class: 'line-edit', type: 'text', value: page.lines[i].text, 'aria-label': (i + 1) + ' 行目を直す' });
    clear(tx).append(input);
    editing = i;
    input.focus();
    input.select();
    input.addEventListener('keydown', (e) => {
      if (e.isComposing || e.keyCode === 229) return; // 日本語の変換中の Enter では動かない
      if (e.key === 'Enter') {
        e.preventDefault();
        commit(i, input.value);
        const next = i + (e.shiftKey ? -1 : 1);
        if (next >= 0 && next < page.lines.length) startEdit(next); else focusList(i);
      } else if (e.key === 'Escape') {
        e.preventDefault();
        editing = null;
        updateRow(i);
        focusList(i);
      } else if (e.key === 'F8') {
        e.preventDefault();
        commit(i, input.value);
        nextReview();
      }
    });
    input.addEventListener('blur', () => { if (editing === i) { commit(i, input.value); } });
  }

  function commit(i, text) {
    const d = S.currentDoc();
    const page = pageOf();
    editing = null;
    if (!page) return;
    const l = page.lines[i];
    if (text === l.text) {
      if (S.needsReview(l)) S.markReviewed(d, page, i, true);
      flash(updateRow(i));
      return;
    }
    S.editLine(d, page, i, text);
    flash(updateRow(i));
  }

  function revert(d, page, i) {
    const before = { text: page.lines[i].text, edited: page.lines[i].edited, reviewed: page.lines[i].reviewed };
    S.restoreLine(d, page, i, { text: RO.applyTextFilters(page.lines[i].orig), edited: false, reviewed: false });
    flash(updateRow(i));
    RO.bus.emit('toast', { kind: 'ok', text: (i + 1) + ' 行目を元の読み取りに戻しました', action: { label: '直した文字に戻す', run: () => { S.restoreLine(d, page, i, before); updateRow(i); } } });
  }

  function confirmLine(i) {
    const d = S.currentDoc();
    const page = pageOf();
    if (!page || !page.lines[i]) return;
    const l = page.lines[i];
    if (l.source !== 'ocr' || l.score * 100 >= S.state.settings.reviewThreshold) return;
    S.markReviewed(d, page, i, !l.reviewed);
    flash(updateRow(i));
  }

  function focusList(i) {
    requestAnimationFrame(() => { const ul = body.querySelector('.lines'); if (ul) ul.focus(); S.selectLine(i, 'list'); });
  }

  function onKey(e) {
    if (editing !== null) return;
    const page = pageOf();
    if (!page) return;
    const i = S.state.currentLine;
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      const n = Math.max(0, Math.min(page.lines.length - 1, i + (e.key === 'ArrowDown' ? 1 : -1)));
      S.selectLine(n, 'list');
    } else if (e.key === 'Enter' && i >= 0) {
      e.preventDefault();
      startEdit(i);
    } else if (e.key === ' ' && i >= 0) {
      e.preventDefault();
      confirmLine(i);
    }
  }

  /** 次の要確認の行へ移る（ファイル・ページをまたいで探す） */
  function nextReview() {
    const docs = S.docs();
    if (!docs.length) return;
    const curDoc = Math.max(0, docs.findIndex((d) => d.id === S.state.currentDocId));
    const order = docs.slice(curDoc).concat(docs.slice(0, curDoc));
    for (let k = 0; k < order.length; k++) {
      const d = order[k];
      const pages = d.pages.slice().sort((a, b) => a.index - b.index);
      for (const p of pages) {
        const startLine = k === 0 && p.index === S.state.currentPage ? S.state.currentLine + 1 : k === 0 && p.index < S.state.currentPage ? Infinity : 0;
        const i = p.lines.findIndex((l, idx) => idx >= startLine && S.needsReview(l));
        if (i >= 0) {
          if (d.id !== S.state.currentDocId || p.index !== S.state.currentPage) S.select(d.id, p.index, i);
          if (S.state.ui.textMode !== 'lines') S.setUi('textMode', 'lines');
          S.selectLine(i, 'review');
          focusList(i);
          return;
        }
      }
    }
    // 先頭から探し直す（今の行より前に残っている場合）
    const any = docs.some((d) => S.reviewCount(d) > 0);
    if (any && S.state.currentLine !== -1) { S.state.currentLine = -1; S.state.currentPage = 0; S.select(docs[0].id, 0, -1); return nextReview(); }
    RO.bus.emit('toast', { kind: 'ok', text: '要確認の行はもうありません' });
  }

  function init() {
    const pane = document.getElementById('text-pane');
    pane.append(bar = el('div', { class: 'pane-bar' }), body = el('div', { class: 'pane-scroll' }),
      help = el('div', { class: 'text-help' }, el('kbd', { text: 'Enter' }), ' 直す・次の行へ　', el('kbd', { text: 'Esc' }), ' やめる　', el('kbd', { text: 'Space' }), ' 確認済み　', el('kbd', { text: 'F8' }), ' 次の要確認'));
    RO.bus.on('selection:changed', render);
    RO.bus.on('doc:updated', (d) => { if (d.id === S.state.currentDocId && editing === null) render(); });
    ['docs:changed', 'ui:changed', 'docs:refresh'].forEach((ev) => RO.bus.on(ev, () => { if (editing === null) render(); }));
    RO.bus.on('settings:changed', ({ key }) => { if (['reviewThreshold', 'joinSameRow', 'pageSeparator', '*'].includes(key) && editing === null) render(); });
    RO.bus.on('line:selected', onSelected);
    RO.bus.on('line:hover', onHover);
    document.addEventListener('keydown', (e) => { if (e.key === 'F8') { e.preventDefault(); nextReview(); } });
    render();
  }

  RO.lines = { init, nextReview };
})();

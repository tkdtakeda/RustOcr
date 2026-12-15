/* ── 履歴：いつ・何を・どの設定で読み取り、どうなったかを後から確かめる（1-22） ── */
(function () {
  'use strict';
  const RO = window.RO;
  const S = RO.store;
  const { el, icon, dateTime, duration } = RO.util;
  const QUALITY = { fast: '速さ優先', balanced: '標準', precise: '精度優先' };

  function badge(h) {
    if (h.state === 'cancelled') return el('span', { class: 'badge warn' }, icon('fa-stop'), '中止');
    if (h.failed) return el('span', { class: 'badge fail' }, icon('fa-circle-xmark'), '失敗あり');
    return el('span', { class: 'badge ok' }, icon('fa-check'), '完了');
  }

  function render(body) {
    const list = S.state.history;
    if (!list.length) {
      body.append(el('p', { class: 'panel-note', text: 'まだ読み取りの記録はありません。読み取るたびに、ここへ結果の要約が残ります。' }));
      return;
    }
    const ul = el('ul', { class: 'card-list' });
    for (const h of list) {
      const o = h.options || { ocr: {}, load: {} };
      const files = el('details', {}, el('summary', { class: 'card-sub', text: 'ファイル ' + h.files.length + ' 件の内訳' }),
        el('ul', { class: 'card-sub' }, ...h.files.map((f) => el('li', {}, f.name + '：' + ({ done: '完了', failed: '失敗', cancelled: '中止' }[f.status] || f.status) + '・' + f.pages + ' 頁・' + f.lines + ' 行' + (f.error ? '（' + f.error + '）' : '')))));
      ul.append(el('li', { class: 'card' },
        el('div', { class: 'card-title' }, el('span', { class: 'grow', text: dateTime(h.startedAt) }), badge(h)),
        el('div', { class: 'card-sub', text: '完了 ' + h.done + '・失敗 ' + h.failed + '・中止 ' + h.cancelled + ' 件／要確認 ' + h.review + ' 行／' + duration(h.finishedAt - h.startedAt) }),
        el('div', { class: 'card-sub', text: (h.engine || '') + '・' + (QUALITY[o.ocr.quality] || '') + '・PDF ' + (o.load.pdf_dpi || '') + ' dpi' + (o.load.pdf_use_text_layer ? '・PDF の文字データを使う' : '') }),
        files));
    }
    body.append(ul, el('div', { class: 'panel-note' }, el('button', {
      type: 'button', class: 'btn small danger',
      onclick: () => {
        const before = S.clearHistory();
        RO.bus.emit('toast', { kind: 'ok', text: '履歴を消しました', action: { label: '元に戻す', run: () => S.restoreHistory(before) } });
      },
    }, icon('fa-trash-can'), '履歴を消す')));
  }

  RO.panels.register({ id: 'history', order: 20, label: '読み取りの履歴', icon: 'fa-clock-rotate-left', render });
})();

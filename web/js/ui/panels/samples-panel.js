/* ── サンプルデータのパネル：目的ごとの見出しで並べる。サンプルだけを消せる。 ── */
(function () {
  'use strict';
  const RO = window.RO;
  const S = RO.store;
  const { el, icon } = RO.util;

  function render(body) {
    const n = RO.samples.count();
    body.append(el('div', { class: 'panel-note' },
      el('div', { style: 'display:flex;gap:8px;flex-wrap:wrap' },
        el('button', { type: 'button', class: 'btn small', onclick: () => RO.samples.load() }, icon('fa-download'), 'すべて読み込む'),
        el('button', { type: 'button', class: 'btn small danger', disabled: !n, title: n ? '' : '入っているサンプルはありません', onclick: RO.samples.clear }, icon('fa-broom'), 'サンプルだけを消す（' + n + ' 件）')),
      el('p', { text: '動きを確かめるための画像です。消しても、自分で入れたファイルは残ります。' })));
    let lastGroup = null;
    let ul = null;
    for (const s of RO.sampleSets.list()) {
      if (s.group !== lastGroup) {
        lastGroup = s.group;
        body.append(el('div', { class: 'card-section', text: s.group }));
        ul = el('ul', { class: 'card-list' });
        body.append(ul);
      }
      const loaded = S.docs().some((d) => d.isSample && d.sampleSet === s.id);
      ul.append(el('li', { class: 'card' },
        el('div', { class: 'card-title' }, el('span', { class: 'grow', text: s.title }),
          loaded ? el('span', { class: 'badge ok' }, icon('fa-check'), '入れました')
            : el('button', { type: 'button', class: 'btn small', onclick: () => RO.samples.load([s.id]) }, icon('fa-plus'), '読み込む')),
        el('div', { class: 'card-sub', text: s.note + '（' + s.file + '）' })));
    }
  }

  RO.panels.register({ id: 'samples', order: 90, bottom: true, label: 'サンプルデータ', icon: 'fa-flask-vial', render, badge: () => RO.samples.count() || null });
})();

/* ── 何も入れていないとき：作業領域全体を大きな受け取り場所にして、最初の一手を示す（1-17） ── */
(function () {
  'use strict';
  const RO = window.RO;
  const S = RO.store;
  const { el, icon, clear } = RO.util;
  let stage, ws;

  function render() {
    const empty = !S.docs().length;
    ws.classList.toggle('is-empty', empty);
    if (!empty) return;
    const fmts = (S.state.server.formats || []).filter((f) => f.available).flatMap((f) => f.extensions);
    clear(stage).append(el('div', {
      class: 'empty-card', role: 'button', tabindex: 0, 'aria-label': 'ファイルを選ぶ',
      onclick: (e) => { if (!e.target.closest('.sample-link')) RO.intake.openPicker(); },
      onkeydown: (e) => { if (e.key === 'Enter') RO.intake.openPicker(); },
    },
    icon('fa-cloud-arrow-up', 'big'),
    el('h2', { text: '読み取りたい画像や PDF を入れてください' }),
    el('p', { text: '何枚でもまとめて入れられます。入れたら右上のボタンで読み取ります。' }),
    el('div', { class: 'ways' },
      el('span', { class: 'way' }, icon('fa-hand-pointer'), 'ここへドラッグ＆ドロップ'),
      el('span', { class: 'way' }, icon('fa-paste'), el('kbd', { text: 'Ctrl+V' }), 'で貼り付け'),
      el('span', { class: 'way' }, icon('fa-folder-open'), 'クリックして選ぶ')),
    el('div', { class: 'formats', text: '対応形式：' + (fmts.length ? fmts.join(' / ') : 'jpg / png / pdf / tif など') }),
    el('div', { class: 'sample-link' }, el('button', { type: 'button', class: 'btn', onclick: (e) => { e.stopPropagation(); RO.samples.load(); } }, icon('fa-flask-vial'), 'まずはサンプルで試す'))));
  }

  function init() {
    stage = document.getElementById('empty-stage');
    ws = document.getElementById('workspace');
    RO.bus.on('docs:changed', render);
    RO.bus.on('server:changed', render);
    render();
  }

  RO.emptyStage = { init };
})();

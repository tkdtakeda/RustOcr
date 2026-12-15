/* ── 読み取り設定のパネル：機能ごとにまとめ、よく使う「読み取り」だけ開いておく ── */
(function () {
  'use strict';
  const RO = window.RO;
  const S = RO.store;
  const { el, icon, flash } = RO.util;
  const openGroups = new Set(['read']);

  function group(id, title, iconName, changed, ...children) {
    const d = el('details', { class: 'group', open: openGroups.has(id) },
      el('summary', {}, icon(iconName), title, changed ? el('span', { class: 'summary-note', text: '変更 ' + changed + ' 件' }) : null, icon('fa-chevron-right', 'chev')),
      el('div', { class: 'group-body' }, ...children));
    d.addEventListener('toggle', () => (d.open ? openGroups.add(id) : openGroups.delete(id)));
    return d;
  }

  function changed(...keys) {
    return keys.filter((k) => JSON.stringify(S.state.settings[k]) !== JSON.stringify(S.DEFAULT_SETTINGS[k])).length;
  }

  /** 設定を変えたら、その欄を光らせて反映を知らせる */
  function bind(input, key, conv) {
    input.addEventListener('change', () => {
      const v = conv ? conv(input) : input.value;
      S.setSetting(key, v);
      flash(input.closest('.field, .check') || input);
    });
    return input;
  }

  function select(key, options) {
    const s = el('select', {});
    for (const [v, label] of options) s.append(el('option', { value: v, selected: String(S.state.settings[key]) === String(v) }, label));
    return bind(s, key, (i) => (typeof S.DEFAULT_SETTINGS[key] === 'number' ? Number(i.value) : i.value));
  }

  function check(key, label, hint) {
    const c = el('input', { type: 'checkbox', checked: !!S.state.settings[key] });
    bind(c, key, (i) => i.checked);
    return el('label', { class: 'check' }, c, el('span', {}, label, hint ? el('span', { class: 'hint', text: hint }) : null));
  }

  function percent(key, min, max) {
    const out = el('output', { text: S.state.settings[key] + '%' });
    const r = el('input', { type: 'range', min, max, step: 5, value: S.state.settings[key], 'aria-label': key });
    r.addEventListener('input', () => (out.textContent = r.value + '%'));
    bind(r, key, (i) => Number(i.value));
    return el('div', { class: 'range-row' }, r, out);
  }

  function render(body) {
    const s = S.state.settings;
    const filterBoxes = RO.textFilters.list().map((f) => {
      const c = el('input', { type: 'checkbox', checked: RO.isFilterOn(f) });
      c.addEventListener('change', () => {
        S.setSetting('filters', Object.assign({}, s.filters, { [f.id]: c.checked }));
        flash(c.closest('.check'));
      });
      return el('label', { class: 'check' }, c, el('span', {}, f.label, el('span', { class: 'hint', text: f.hint })));
    });
    const filtersChanged = RO.textFilters.list().filter((f) => (s.filters || {})[f.id] !== undefined && s.filters[f.id] !== !!f.defaultOn).length;

    body.append(
      group('read', '読み取り', 'fa-wand-magic-sparkles', changed('quality', 'useAngleCls', 'pdfUseTextLayer', 'pdfDpi', 'dropScore'),
        el('div', { class: 'field' }, el('label', { text: '速さと精度' }),
          select('quality', [['fast', '速さ優先（小さな字は見落としやすい）'], ['balanced', '標準'], ['precise', '精度優先（小さな字・手書き向け、遅い）']])),
        check('useAngleCls', '向き・傾きを自動で直して読む', '斜め・横向き・逆さまに取り込んだページや、逆さまの行を正しい向きにしてから読みます。外すと少し速くなります'),
        check('pdfUseTextLayer', 'PDF に文字データがあれば、それを使う', 'OCR より速く正確です。画像として読み直したいときは外します'),
        el('div', { class: 'field' }, el('label', { text: 'PDF を画像にするときの細かさ' }),
          select('pdfDpi', [[150, '150 dpi（速い）'], [200, '200 dpi（標準）'], [300, '300 dpi（小さな字向け・遅い）']])),
        el('div', { class: 'field' }, el('span', { class: 'label', text: '捨てる行の基準（確からしさがこれ未満の行は出さない）' }), percent('dropScore', 0, 70)),
        el('p', { class: 'hint', text: 'この欄の変更は、次に読み取るときから反映されます。' })),
      group('review', '確認', 'fa-magnifying-glass', changed('reviewThreshold'),
        el('div', { class: 'field' }, el('span', { class: 'label', text: '「要確認」にする基準（確からしさがこれ未満）' }), percent('reviewThreshold', 50, 100),
          el('span', { class: 'hint', text: '確からしさ＝OCR が各文字をどれだけ確信して読んだかの平均。手書きは低くなりがちです。すぐに反映されます。' }))),
      group('filters', '表記の補正', 'fa-spell-check', filtersChanged, ...filterBoxes,
        el('p', { class: 'hint', text: '元の読み取り結果は残るので、外すと元に戻ります。自分で直した行は変わりません。' })),
      group('output', '出力のまとめ方', 'fa-file-export', changed('joinSameRow', 'pageSeparator'),
        el('div', { class: 'field' }, el('label', { text: '同じ行に並んだ項目の区切り' }), select('joinSameRow', [['space', '空白（文章向け）'], ['tab', 'タブ（表を Excel に貼るとき）']])),
        check('pageSeparator', '複数ページのとき「--- 2 ページ ---」の区切りを入れる')),
      group('view', '表示', 'fa-text-height', changed('density'),
        el('div', { class: 'field' }, el('label', { text: '文字の大きさと余白' }), select('density', [['compact', 'コンパクト'], ['standard', '標準'], ['comfortable', 'ゆったり']]))),
      el('div', { class: 'panel-note' },
        el('button', {
          type: 'button', class: 'btn small', disabled: !S.changedSettingsCount(), title: S.changedSettingsCount() ? '' : '初期値から変えた設定はありません',
          onclick: () => {
            const before = JSON.parse(JSON.stringify(S.state.settings));
            S.resetSettings();
            RO.bus.emit('toast', { kind: 'ok', text: '設定を初期値に戻しました', action: { label: '元に戻す', run: () => { for (const k of Object.keys(before)) S.setSetting(k, before[k]); } } });
          },
        }, icon('fa-rotate-left'), '初期値に戻す'),
        ' 設定はこのブラウザに自動で保存されます。'),
    );
  }

  RO.panels.register({
    id: 'settings', order: 10, label: '読み取り設定', icon: 'fa-sliders', render,
    badge: () => S.changedSettingsCount() || null,
  });
  // 初期値に戻したときなど、まとめて変わったときだけ描き直す（入力中の欄を消さないため）
  RO.bus.on('settings:changed', ({ key }) => { if (key === '*' && S.state.ui.panel === 'settings') RO.bus.emit('ui:changed', { key: 'panel-refresh' }); });
})();

/* ── サンプルデータ：目的ごとに並べ、読み込むだけで動きを確かめられる。
   「サンプルだけを消す」で、自分で入れたファイルは残したまま消せる（基本設計 11）。 */
(function () {
  'use strict';
  const RO = window.RO;
  const S = RO.store;

  const SETS = [
    { id: 'invoice', group: '印字の書類', title: '請求書（横書き）', file: 'invoice.png', note: '基本の動き。表の行はタブ区切りでも出せます' },
    { id: 'table', group: '印字の書類', title: '表（見積書）', file: 'table.png', note: '同じ行の項目をまとめて読む順を確かめる' },
    { id: 'vertical', group: '印字の書類', title: '縦書きの文章', file: 'vertical.png', note: '右の列から左へ読む順になる' },
    { id: 'handwriting', group: '手書き', title: '手書き風のメモ', file: 'handwriting.png', note: '手書き風の字体で作った画像。要確認の行が出やすい' },
    { id: 'photo', group: '写真・スキャン', title: '斜めに撮った写真', file: 'photo.jpg', note: '傾き・影・ざらつきのある写真' },
    { id: 'upside', group: '写真・スキャン', title: '上下逆さまのスキャン', file: 'upside-down.png', note: 'ページを正しい向きに直して読む' },
    { id: 'skewed', group: '写真・スキャン', title: '傾いたスキャン', file: 'skewed.png', note: '5° 傾いた表。まっすぐにしてから読むので、表の行の順が崩れない' },
    { id: 'sideways', group: '写真・スキャン', title: '横向きのスキャン', file: 'sideways.png', note: '90° 回ったページを自動で正しい向きに直す。回転ボタンで読み直しも試せる' },
    { id: 'fax', group: '複数ページ', title: 'FAX（TIFF・2 ページ）', file: 'fax-2pages.tif', note: '白黒 2 値・FAX 圧縮の複数ページ TIFF' },
    { id: 'scanpdf', group: '複数ページ', title: 'スキャンした PDF（2 ページ）', file: 'scan-2pages.pdf', note: '文字データの無い PDF は OCR する' },
    { id: 'textpdf', group: '複数ページ', title: '文字データ入りの PDF', file: 'text-layer.pdf', note: 'OCR せずに PDF の文字を取り出す（速くて正確）' },
  ];
  SETS.forEach((s, i) => RO.sampleSets.register(Object.assign({ order: i }, s)));

  async function load(ids) {
    const sets = (ids || RO.sampleSets.list().map((s) => s.id)).map((id) => RO.sampleSets.get(id)).filter(Boolean);
    const files = [];
    const failed = [];
    for (const s of sets) {
      try {
        const res = await fetch('samples/' + s.file, { cache: 'no-store' });
        if (!res.ok) throw new Error(res.status);
        const blob = await res.blob();
        files.push({ set: s, file: new File([blob], s.file, { type: blob.type }) });
      } catch (_) {
        failed.push(s.title);
      }
    }
    for (const f of files) S.addDocs([f.file], { isSample: true, sampleSet: f.set.id });
    if (failed.length) RO.bus.emit('toast', { kind: 'fail', text: 'サンプルを読み込めませんでした：' + failed.join('、') });
    else RO.bus.emit('toast', { kind: 'ok', text: 'サンプル ' + files.length + ' 件を入れました。右上のボタンで読み取れます' });
  }

  function clear() {
    const ids = S.docs().filter((d) => d.isSample).map((d) => d.id);
    if (!ids.length) return;
    const removed = S.removeDocs(ids);
    RO.bus.emit('toast', {
      kind: 'ok',
      text: 'サンプル ' + removed.length + ' 件を消しました（自分で入れたファイルは残っています）',
      action: { label: '元に戻す', run: () => S.restoreDocs(removed) },
    });
  }

  RO.samples = { load, clear, count: () => S.docs().filter((d) => d.isSample).length };
})();

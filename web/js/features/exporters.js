/* ── 文字のまとめ方と出力形式。形式は登録簿に足すだけで、保存メニューに並ぶ。 ── */
(function () {
  'use strict';
  const RO = window.RO;
  const S = RO.store;

  /** 1 文書の文字を、読む順の文章にする。 */
  function textOf(doc, opt) {
    const s = Object.assign({}, S.state.settings, opt || {});
    const sep = s.joinSameRow === 'tab' ? '\t' : ' ';
    const out = [];
    for (const p of doc.pages) {
      const rows = new Map();
      for (const l of p.lines) {
        if (!rows.has(l.row)) rows.set(l.row, []);
        rows.get(l.row).push(l.text);
      }
      const body = Array.from(rows.keys()).sort((a, b) => a - b).map((r) => rows.get(r).join(sep)).join('\n');
      if (s.pageSeparator && doc.pages.length > 1) out.push('--- ' + (p.index + 1) + ' ページ ---');
      out.push(body);
    }
    return out.join('\n');
  }

  function combined(docs) {
    if (docs.length === 1) return textOf(docs[0]);
    return docs.map((d) => '■ ' + d.name + '\n' + textOf(d)).join('\n\n');
  }

  function stamp() {
    const d = new Date();
    const p = (n) => String(n).padStart(2, '0');
    return d.getFullYear() + p(d.getMonth() + 1) + p(d.getDate()) + '_' + p(d.getHours()) + p(d.getMinutes());
  }

  function baseName(docs) {
    if (docs.length === 1) return RO.util.safeFileName(docs[0].name.replace(/\.[^.]+$/, ''));
    return 'OCR結果_' + docs.length + '件_' + stamp();
  }

  async function copyText(text) {
    try {
      await navigator.clipboard.writeText(text);
      return true;
    } catch (_) {
      const ta = RO.util.el('textarea', { style: 'position:fixed;left:-9999px' });
      ta.value = text;
      document.body.append(ta);
      ta.select();
      const ok = document.execCommand('copy');
      ta.remove();
      return ok;
    }
  }

  RO.text = { textOf, combined, copyText };

  RO.exporters.register({
    id: 'clipboard',
    order: 10,
    label: 'クリップボードにコピー',
    verb: 'コピーする',
    icon: 'fa-copy',
    async run(docs) {
      const text = combined(docs);
      const ok = await copyText(text);
      return ok
        ? { kind: 'ok', text: docs.length + ' 件の文字をコピーしました（' + RO.util.num(text.length) + ' 文字）' }
        : { kind: 'fail', text: 'コピーできませんでした。テキストで保存してください' };
    },
  });

  RO.exporters.register({
    id: 'txt',
    order: 20,
    label: 'テキスト（.txt）で保存',
    verb: '.txt で保存する',
    icon: 'fa-file-lines',
    run(docs) {
      const name = baseName(docs) + '.txt';
      RO.util.downloadBlob(new Blob([combined(docs).replace(/\n/g, '\r\n')], { type: 'text/plain;charset=utf-8' }), name);
      return { kind: 'ok', text: '「' + name + '」を保存しました（ブラウザのダウンロード先）' };
    },
  });

  RO.exporters.register({
    id: 'csv',
    order: 30,
    label: 'CSV（Excel 向け・行ごと）で保存',
    verb: 'CSV で保存する',
    icon: 'fa-file-csv',
    run(docs) {
      const head = ['ファイル', 'ページ', '行番号', '段', '文字', '確からしさ(%)', '要確認', '修正済み', '出どころ', '左上x', '左上y', '右下x', '右下y'];
      const q = (v) => '"' + String(v).replace(/"/g, '""') + '"';
      const rows = [head.map(q).join(',')];
      for (const d of docs) for (const p of d.pages) p.lines.forEach((l, i) => {
        const xs = l.quad.map((pt) => pt[0]);
        const ys = l.quad.map((pt) => pt[1]);
        rows.push([d.name, p.index + 1, i + 1, l.row + 1, l.text, Math.round(l.score * 100), S.needsReview(l) ? '要確認' : '', l.edited ? '修正済み' : '',
          l.source === 'pdf-text' ? 'PDFの文字' : 'OCR', Math.round(Math.min(...xs)), Math.round(Math.min(...ys)), Math.round(Math.max(...xs)), Math.round(Math.max(...ys))].map(q).join(','));
      });
      const name = baseName(docs) + '.csv';
      RO.util.downloadBlob(new Blob(['\uFEFF' + rows.join('\r\n')], { type: 'text/csv;charset=utf-8' }), name);
      return { kind: 'ok', text: '「' + name + '」を保存しました（' + RO.util.num(rows.length - 1) + ' 行）' };
    },
  });

  RO.exporters.register({
    id: 'json',
    order: 40,
    label: 'JSON（位置・確からしさ付き）で保存',
    verb: 'JSON で保存する',
    icon: 'fa-file-code',
    run(docs) {
      const data = {
        exported_at: new Date().toISOString(),
        engine: (S.state.server.engine || {}).name,
        documents: docs.map((d) => ({
          name: d.name,
          format: d.format,
          text: textOf(d),
          pages: d.pages.map((p) => ({
            page: p.index + 1, width: p.width, height: p.height, source: p.source,
            // 座標（quad）は、画面に出した画像のもの：元の画像の傾き（skew 度）を直し、さらに時計回りに rotation 度回した画像
            rotation: p.rotation || 0, rotation_origin: p.rotationOrigin || 'none', skew: p.skew, deskew_state: p.deskewState,
            lines: p.lines.map((l) => ({ text: l.text, original_text: l.orig, score: l.score, row: l.row, vertical: l.vertical, edited: l.edited, quad: l.quad })),
          })),
        })),
      };
      const name = baseName(docs) + '.json';
      RO.util.downloadBlob(new Blob([JSON.stringify(data, null, 2)], { type: 'application/json' }), name);
      return { kind: 'ok', text: '「' + name + '」を保存しました' };
    },
  });

  /** 出力の実行（主ボタン・メニューから共通で呼ぶ）。 */
  RO.exportDocs = async function (formatId, docs) {
    const ex = RO.exporters.get(formatId) || RO.exporters.get('clipboard');
    const target = (docs || S.docs()).filter((d) => d.pages && d.pages.length);
    if (!target.length) {
      RO.bus.emit('toast', { kind: 'warn', text: '出力できる結果がまだありません。先に読み取ってください' });
      return;
    }
    const r = await ex.run(target);
    if (r) RO.bus.emit('toast', r);
  };
})();

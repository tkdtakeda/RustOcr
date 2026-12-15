/* ── ファイルの受け取り：Ctrl+V・ドラッグ＆ドロップ・ファイル選択（基本設計 6） ── */
(function () {
  'use strict';
  const RO = window.RO;
  const FALLBACK_EXT = ['jpg', 'jpeg', 'jpe', 'jfif', 'png', 'bmp', 'dib', 'gif', 'webp', 'tif', 'tiff', 'pdf', 'ico', 'tga', 'pnm', 'pbm', 'pgm', 'ppm', 'qoi'];
  let picker = null;

  function formats() {
    return RO.store.state.server.formats || [];
  }

  /** 受け付けられるか。だめなら理由を返す。 */
  function check(file) {
    const ext = RO.util.ext(file.name);
    const fmt = formats().find((f) => f.extensions.includes(ext));
    if (fmt && !fmt.available) return fmt.reason || fmt.name + ' は使えません';
    if (fmt) return null;
    if (!formats().length && FALLBACK_EXT.includes(ext)) return null;
    if (/^image\//.test(file.type) || file.type === 'application/pdf') return null;
    return '「' + file.name + '」は対応していない形式です（拡張子：' + (ext || 'なし') + '）';
  }

  function accept(fileList, origin) {
    const files = Array.from(fileList || []);
    if (!files.length) return [];
    const ok = [];
    const ng = [];
    for (const f of files) {
      const reason = check(f);
      if (reason) ng.push(reason); else ok.push(f);
    }
    if (ng.length) RO.bus.emit('toast', { kind: 'warn', text: ng.length === 1 ? ng[0] : ng.length + ' 件は入れられませんでした：' + ng[0] });
    if (!ok.length) return [];
    const added = RO.store.addDocs(ok);
    RO.bus.emit('toast', { kind: 'ok', text: added.length + ' 件を入れました' + (origin ? '（' + origin + '）' : '') });
    return added;
  }

  function openPicker() {
    if (!picker) {
      picker = RO.util.el('input', { type: 'file', multiple: true, hidden: true });
      picker.addEventListener('change', () => { accept(picker.files, 'ファイル選択'); picker.value = ''; });
      document.body.append(picker);
    }
    const exts = formats().filter((f) => f.available).flatMap((f) => f.extensions);
    picker.accept = (exts.length ? exts : FALLBACK_EXT).map((e) => '.' + e).join(',');
    picker.click();
  }

  function onPaste(e) {
    const t = e.target;
    if (t && (t.tagName === 'INPUT' || t.tagName === 'TEXTAREA' || t.isContentEditable)) return;
    const items = Array.from((e.clipboardData && e.clipboardData.items) || []);
    const files = items.filter((i) => i.kind === 'file').map((i) => i.getAsFile()).filter(Boolean);
    if (!files.length) return;
    e.preventDefault();
    const stamp = RO.util.clock(Date.now()).replace(/:/g, '');
    const named = files.map((f, i) => {
      const ext = (f.type.split('/')[1] || 'png').replace('jpeg', 'jpg');
      const name = f.name && f.name !== 'image.png' ? f.name : '貼り付け_' + stamp + (files.length > 1 ? '_' + (i + 1) : '') + '.' + ext;
      return new File([f], name, { type: f.type });
    });
    accept(named, 'Ctrl+V');
  }

  function init() {
    let depth = 0;
    const root = document.documentElement;
    const hasFiles = (e) => e.dataTransfer && Array.from(e.dataTransfer.types || []).includes('Files');
    window.addEventListener('dragenter', (e) => { if (!hasFiles(e)) return; depth++; root.classList.add('is-dragging'); });
    window.addEventListener('dragleave', () => { depth = Math.max(0, depth - 1); if (!depth) root.classList.remove('is-dragging'); });
    window.addEventListener('dragover', (e) => { if (hasFiles(e)) e.preventDefault(); });
    window.addEventListener('drop', (e) => {
      if (!hasFiles(e)) return;
      e.preventDefault();
      depth = 0;
      root.classList.remove('is-dragging');
      accept(e.dataTransfer.files, 'ドロップ');
    });
    window.addEventListener('paste', onPaste);
  }

  RO.intake = { init, accept, openPicker, check };
})();

/* ── Store：状態は 1 か所でまとめて持つ（依存の向きを一方向に：基本設計 9）
   変更は必ずここの関数を通し、変わったことを bus で知らせる。 */
(function () {
  'use strict';
  const RO = window.RO;
  const KEY_SETTINGS = 'rust-ocr.settings.v1';
  const KEY_HISTORY = 'rust-ocr.history.v1';
  const KEY_UI = 'rust-ocr.ui.v1';
  const HISTORY_MAX = 50;

  const DEFAULT_SETTINGS = Object.freeze({
    quality: 'balanced',
    useAngleCls: true,
    pdfUseTextLayer: true,
    pdfDpi: 200,
    reviewThreshold: 80,
    dropScore: 30,
    filters: {},
    joinSameRow: 'space',
    pageSeparator: true,
    density: 'standard',
    exportFormat: 'clipboard',
  });

  function load(key, fallback) {
    try {
      const v = JSON.parse(localStorage.getItem(key));
      return v === null || v === undefined ? fallback : v;
    } catch (_) {
      return fallback;
    }
  }

  function save(key, value) {
    try {
      localStorage.setItem(key, JSON.stringify(value));
      return true;
    } catch (e) {
      RO.bus.emit('toast', { kind: 'warn', text: 'ブラウザに保存できませんでした（保存できる量を超えた可能性があります）' });
      return false;
    }
  }

  const state = {
    docs: [],
    currentDocId: null,
    currentPage: 0,
    currentLine: -1,
    filter: 'all',
    settings: Object.assign({}, DEFAULT_SETTINGS, load(KEY_SETTINGS, {})),
    history: load(KEY_HISTORY, []),
    ui: Object.assign({ panel: null, filesOpen: null, textMode: 'lines', showBoxes: true }, load(KEY_UI, {})),
    server: { reachable: null, engine: null, formats: [], defaults: null },
    job: null,
  };

  const S = {
    state,
    DEFAULT_SETTINGS,

    // ── 文書 ──
    docs() { return state.docs; },
    doc(id) { return state.docs.find((d) => d.id === id) || null; },
    currentDoc() { return S.doc(state.currentDocId); },
    currentPageData() {
      const d = S.currentDoc();
      return d && d.pages ? d.pages.find((p) => p.index === state.currentPage) || null : null;
    },

    addDocs(files, extra) {
      const added = files.map((f) => ({
        id: RO.util.uid('doc'),
        name: f.name || '貼り付けた画像.png',
        size: f.size,
        ext: RO.util.ext(f.name),
        blob: f,
        isSample: !!(extra && extra.isSample),
        sampleSet: extra && extra.sampleSet,
        status: 'pending',
        error: null,
        format: null,
        jobId: null,
        fileIndex: null,
        pageTotal: null,
        pages: [],
        localUrl: /^image\/(png|jpeg|gif|webp|bmp)$/.test(f.type) ? URL.createObjectURL(f) : null,
        addedAt: Date.now(),
      }));
      state.docs.push(...added);
      if (!state.currentDocId && added.length) S.select(added[0].id);
      RO.bus.emit('docs:changed', { added });
      return added;
    },

    /** 一覧から外す。取り消し用に、外したものと位置を返す。 */
    removeDocs(ids) {
      const removed = [];
      state.docs = state.docs.filter((d, i) => {
        if (ids.includes(d.id)) { removed.push({ doc: d, index: i }); return false; }
        return true;
      });
      if (ids.includes(state.currentDocId)) S.select(state.docs.length ? state.docs[0].id : null);
      RO.bus.emit('docs:changed', { removed });
      return removed;
    },

    restoreDocs(removed) {
      for (const r of removed.sort((a, b) => a.index - b.index)) state.docs.splice(r.index, 0, r.doc);
      if (!state.currentDocId && state.docs.length) S.select(state.docs[0].id);
      RO.bus.emit('docs:changed', { restored: removed });
    },

    updateDoc(id, patch) {
      const d = S.doc(id);
      if (!d) return;
      Object.assign(d, patch);
      RO.bus.emit('doc:updated', d);
    },

    // ── 選択 ──
    select(docId, page, line) {
      state.currentDocId = docId;
      state.currentPage = page || 0;
      state.currentLine = line === undefined ? -1 : line;
      RO.bus.emit('selection:changed', { docId, page: state.currentPage, line: state.currentLine });
    },
    selectPage(page) {
      state.currentPage = page;
      state.currentLine = -1;
      RO.bus.emit('selection:changed', { docId: state.currentDocId, page, line: -1 });
    },
    selectLine(line, origin) {
      state.currentLine = line;
      RO.bus.emit('line:selected', { line, origin });
    },

    // ── 行 ──
    needsReview(line) {
      return line.source === 'ocr' && !line.edited && !line.reviewed && line.score * 100 < state.settings.reviewThreshold;
    },
    reviewCount(doc) {
      let n = 0;
      for (const p of doc.pages || []) for (const l of p.lines) if (S.needsReview(l)) n++;
      return n;
    },
    totalReviewCount() {
      return state.docs.reduce((a, d) => a + S.reviewCount(d), 0);
    },
    editLine(doc, page, index, text) {
      const l = page.lines[index];
      const before = { text: l.text, edited: l.edited, reviewed: l.reviewed };
      l.text = text;
      l.edited = text !== l.orig;
      l.reviewed = true;
      RO.bus.emit('line:edited', { doc, page, index, before });
      return before;
    },
    restoreLine(doc, page, index, before) {
      Object.assign(page.lines[index], before);
      RO.bus.emit('line:edited', { doc, page, index });
    },
    markReviewed(doc, page, index, value) {
      page.lines[index].reviewed = value;
      RO.bus.emit('line:edited', { doc, page, index });
    },

    // ── 絞り込み ──
    setFilter(f) {
      state.filter = f;
      RO.bus.emit('filter:changed', f);
    },

    // ── 設定 ──
    setSetting(key, value) {
      state.settings[key] = value;
      save(KEY_SETTINGS, state.settings);
      RO.bus.emit('settings:changed', { key, value });
    },
    resetSettings() {
      state.settings = JSON.parse(JSON.stringify(DEFAULT_SETTINGS));
      save(KEY_SETTINGS, state.settings);
      RO.bus.emit('settings:changed', { key: '*' });
    },
    changedSettingsCount() {
      return Object.keys(DEFAULT_SETTINGS).filter(
        (k) => k !== 'exportFormat' && JSON.stringify(state.settings[k]) !== JSON.stringify(DEFAULT_SETTINGS[k])
      ).length;
    },

    // ── 画面の開閉 ──
    setUi(key, value) {
      state.ui[key] = value;
      save(KEY_UI, { panel: state.ui.panel, textMode: state.ui.textMode, showBoxes: state.ui.showBoxes });
      RO.bus.emit('ui:changed', { key, value });
    },

    // ── サーバー・実行中の処理 ──
    setServer(patch) {
      Object.assign(state.server, patch);
      RO.bus.emit('server:changed', state.server);
    },
    setJob(job) {
      state.job = job;
      RO.bus.emit('job:changed', job);
    },

    // ── 履歴（1-22） ──
    addHistory(entry) {
      state.history.unshift(entry);
      state.history = state.history.slice(0, HISTORY_MAX);
      save(KEY_HISTORY, state.history);
      RO.bus.emit('history:changed');
    },
    clearHistory() {
      const before = state.history;
      state.history = [];
      save(KEY_HISTORY, state.history);
      RO.bus.emit('history:changed');
      return before;
    },
    restoreHistory(list) {
      state.history = list;
      save(KEY_HISTORY, state.history);
      RO.bus.emit('history:changed');
    },
  };

  RO.store = S;
})();

/* ── 読み取りの実行：送る → 進み具合を取りに行く → 結果を文書に反映する ── */
(function () {
  'use strict';
  const RO = window.RO;
  const S = RO.store;
  const POLL_MS = 400;
  /** これだけ進捗が変わらなければ「停止の可能性」を表示する */
  const STALL_MS = 20000;
  let timer = null;
  let failures = 0;

  function optionsFromSettings() {
    const s = S.state.settings;
    return {
      ocr: {
        quality: s.quality,
        use_angle_cls: !!s.useAngleCls,
        box_thresh: 0.5,
        unclip_ratio: 1.6,
        drop_score: Math.max(0, Math.min(1, s.dropScore / 100)),
      },
      load: { pdf_dpi: Number(s.pdfDpi) || 200, pdf_use_text_layer: !!s.pdfUseTextLayer },
      // 「向きを自動で直す」1 つで、ページの向き（90° 単位）と行の向き（180°）の両方を切り替える
      auto_rotate_page: !!s.useAngleCls,
    };
  }

  /** 読み取り待ちの文書（または指定の文書）を 1 つのジョブとして送る。 */
  async function run(docIds) {
    if (S.state.job && S.state.job.active) {
      RO.bus.emit('toast', { kind: 'warn', text: 'いまの読み取りが終わってから実行してください' });
      return;
    }
    const docs = (docIds ? docIds.map(S.doc) : S.docs().filter((d) => d.status === 'pending')).filter(Boolean);
    if (!docs.length) return;
    const options = optionsFromSettings();
    const startedAt = Date.now();
    for (const d of docs) S.updateDoc(d.id, { status: 'queued', error: null, pages: [], pageTotal: null });
    S.setJob({ active: true, id: null, docIds: docs.map((d) => d.id), startedAt, snapshot: null, sending: true, options });
    let created;
    try {
      created = await RO.api.createJob(docs, options);
    } catch (e) {
      for (const d of docs) S.updateDoc(d.id, { status: 'failed', error: e.message });
      S.setJob({ active: false, id: null, docIds: [], startedAt, failed: e.message });
      RO.bus.emit('toast', { kind: 'fail', text: e.message });
      return;
    }
    docs.forEach((d, i) => S.updateDoc(d.id, { jobId: created.id, fileIndex: i }));
    S.setJob(Object.assign({}, S.state.job, { id: created.id, sending: false }));
    failures = 0;
    poll();
  }

  const TURN_WORD = { 90: '右に 90°', 180: '180°', 270: '左に 90°' };

  /** 1 ページだけを読み直す。結果は差し替え、元に戻せる。
      how.rotation：傾きを直した後に時計回りに回す角度（90° 単位）、how.deskew：傾きを自動で直すか、how.label：通知の文 */
  async function rereadPage(docId, pageIndex, how) {
    if (S.state.job && S.state.job.active) {
      RO.bus.emit('toast', { kind: 'warn', text: 'いまの読み取りが終わってから実行してください' });
      return;
    }
    const d = S.doc(docId);
    const previous = d && d.pages.find((p) => p.index === pageIndex);
    if (!previous) return;
    const rotation = ((((how.rotation || 0) % 360) + 360) % 360);
    const options = Object.assign(optionsFromSettings(), { target: { page: pageIndex, rotation, deskew: how.deskew !== false } });
    const startedAt = Date.now();
    const prevJob = S.state.job;
    previous.rereading = true;
    S.updateDoc(d.id, {});
    S.setJob({ active: true, id: null, docIds: [d.id], startedAt, snapshot: null, sending: true, options,
      target: { docId: d.id, page: pageIndex, rotation, label: how.label || (rotation === 0 ? '元の向き' : TURN_WORD[rotation] + ' 回した向き') + 'で読み直しました', previous, prevResult: prevJob && prevJob.result, prevJobId: d.jobId, prevFileIndex: d.fileIndex } });
    let created;
    try {
      created = await RO.api.createJob([d], options);
    } catch (e) {
      previous.rereading = false;
      S.updateDoc(d.id, {});
      S.setJob(Object.assign({}, prevJob || {}, { active: false }));
      RO.bus.emit('toast', { kind: 'fail', text: e.message });
      return;
    }
    S.updateDoc(d.id, { jobId: created.id, fileIndex: 0 });
    S.setJob(Object.assign({}, S.state.job, { id: created.id, sending: false }));
    failures = 0;
    poll();
  }

  /** ページの読み直しの後始末：差し替えを知らせて「元に戻す」を出す。失敗したら元のまま。 */
  function finishReread(job, snap, errorText) {
    const t = job.target;
    const d = S.doc(t.docId);
    S.setJob({ active: false, id: job.id, docIds: job.docIds, startedAt: job.startedAt, finishedAt: Date.now(), snapshot: snap, result: t.prevResult });
    if (!d) return;
    t.previous.rereading = false;
    const fresh = d.pages.find((p) => p.index === t.page && p.jobId === job.id);
    if (!fresh) {
      // 元のページは残っている。文書の紐付けも元に戻す
      S.updateDoc(d.id, { jobId: t.prevJobId, fileIndex: t.prevFileIndex });
      const f = snap && snap.files[0];
      RO.bus.emit('toast', { kind: 'fail', text: (t.page + 1) + ' ページ目を読み直せませんでした：' + ((f && f.error) || errorText || '中止しました') });
      return;
    }
    if (S.state.currentDocId === d.id && S.state.currentPage === t.page) S.selectPage(t.page);
    RO.bus.emit('toast', {
      kind: 'ok',
      text: (d.pageTotal > 1 ? (t.page + 1) + ' ページ目を' : '') + t.label + '（' + fresh.lines.length + ' 行）',
      action: { label: '元に戻す', run: () => replacePage(d, t.previous) },
    });
  }

  function replacePage(d, page) {
    d.pages = d.pages.filter((p) => p.index !== page.index).concat([page]).sort((a, b) => a.index - b.index);
    S.updateDoc(d.id, { pages: d.pages });
    if (S.state.currentDocId === d.id && S.state.currentPage === page.index) S.selectPage(page.index);
  }

  async function cancel() {
    const job = S.state.job;
    if (!job || !job.id) return;
    try {
      await RO.api.cancel(job.id);
      RO.bus.emit('toast', { kind: 'info', text: '中止を受け付けました。区切りのよいところで止めます' });
    } catch (e) {
      RO.bus.emit('toast', { kind: 'fail', text: e.message });
    }
  }

  function poll() {
    clearTimeout(timer);
    timer = setTimeout(tick, POLL_MS);
  }

  async function tick() {
    const job = S.state.job;
    if (!job || !job.id) return;
    let snap;
    try {
      snap = await RO.api.job(job.id);
      failures = 0;
    } catch (e) {
      failures++;
      S.setJob(Object.assign({}, job, { commError: e.message, commFailures: failures }));
      if (e.network && failures >= 3) S.setServer({ reachable: false, error: e.message });
      if (!e.network) return finish(job, null, e.message);
      return poll();
    }
    apply(job, snap);
    const stalledFor = snap.state === 'running' ? snap.server_time - snap.progress.updated_at : 0;
    S.setJob(Object.assign({}, job, { snapshot: snap, commError: null, stalled: stalledFor > STALL_MS, stalledSince: snap.progress.updated_at }));
    if (snap.state === 'done' || snap.state === 'cancelled') return finish(job, snap);
    poll();
  }

  /** サーバーの状態を、文書の状態と結果に写す。 */
  function apply(job, snap) {
    job.docIds.forEach((docId, fi) => {
      const d = S.doc(docId);
      const f = snap.files[fi];
      if (!d || !f || d.jobId !== snap.id) return;
      // このジョブの結果として、まだ取り込んでいないページ（読み直しでは同じ番号のページを差し替える）
      const fresh = f.pages.filter((p) => !d.pages.some((q) => q.index === p.index && q.jobId === snap.id));
      if (job.target) {
        if (fresh.length) for (const p of fresh) replacePage(d, toPage(snap.id, fi, p));
        return;
      }
      const status = f.status === 'waiting' ? 'queued' : f.status;
      const changed = status !== d.status || fresh.length || f.page_total !== d.pageTotal || f.error !== d.error;
      if (!changed) return;
      if (fresh.length) {
        d.pages = d.pages.filter((q) => !fresh.some((p) => p.index === q.index)).concat(fresh.map((p) => toPage(snap.id, fi, p)));
        d.pages.sort((a, b) => a.index - b.index);
      }
      S.updateDoc(docId, { status, error: f.error, format: f.format, pageTotal: f.page_total });
    });
  }

  function toPage(jobId, fileIndex, p) {
    return {
      index: p.index,
      width: p.width,
      height: p.height,
      source: p.source,
      elapsedMs: p.elapsed_ms,
      jobId,
      rotation: p.rotation || 0,
      rotationOrigin: p.rotation_origin || 'none',
      orientationConfidence: p.orientation_confidence,
      skew: typeof p.skew === 'number' ? p.skew : null,
      deskewState: p.deskew_state || 'off',
      imageUrl: RO.api.pageImageUrl(jobId, fileIndex, p.index),
      lines: p.lines.map((l) => ({
        orig: l.text,
        text: RO.applyTextFilters ? RO.applyTextFilters(l.text) : l.text,
        score: l.score,
        quad: l.quad,
        vertical: l.vertical,
        row: l.row,
        source: l.source,
        edited: false,
        reviewed: false,
      })),
    };
  }

  function finish(job, snap, errorText) {
    clearTimeout(timer);
    if (job.target) return finishReread(job, snap, errorText);
    const docs = job.docIds.map(S.doc).filter(Boolean);
    const count = (st) => docs.filter((d) => d.status === st).length;
    if (errorText) for (const d of docs) if (d.status === 'queued' || d.status === 'running') S.updateDoc(d.id, { status: 'failed', error: errorText });
    const summary = {
      id: RO.util.uid('run'),
      jobId: job.id,
      startedAt: job.startedAt,
      finishedAt: Date.now(),
      state: snap ? snap.state : 'failed',
      engine: snap ? snap.engine : '',
      options: job.options,
      files: docs.map((d) => ({ name: d.name, status: d.status, pages: d.pages.length, lines: d.pages.reduce((a, p) => a + p.lines.length, 0), error: d.error })),
      done: count('done'),
      failed: count('failed'),
      cancelled: count('cancelled'),
      review: docs.reduce((a, d) => a + S.reviewCount(d), 0),
    };
    S.addHistory(summary);
    S.setJob({ active: false, id: job.id, docIds: job.docIds, startedAt: job.startedAt, finishedAt: summary.finishedAt, snapshot: snap, result: summary });
    const parts = [summary.done + ' 件完了'];
    if (summary.failed) parts.push('失敗 ' + summary.failed + ' 件');
    if (summary.cancelled) parts.push('中止 ' + summary.cancelled + ' 件');
    if (summary.review) parts.push('要確認 ' + summary.review + ' 行');
    RO.bus.emit('toast', {
      kind: summary.failed ? 'warn' : 'ok',
      text: '読み取りが終わりました：' + parts.join('・') + '（' + RO.util.duration(summary.finishedAt - summary.startedAt) + '）',
    });
  }

  RO.jobRunner = { run, rereadPage, cancel, optionsFromSettings };
})();

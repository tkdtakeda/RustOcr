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
      const status = f.status === 'waiting' ? 'queued' : f.status;
      const newPages = f.pages.filter((p) => !d.pages.some((q) => q.index === p.index));
      const changed = status !== d.status || newPages.length || f.page_total !== d.pageTotal || f.error !== d.error;
      if (!changed) return;
      for (const p of newPages) d.pages.push(toPage(snap.id, fi, p));
      d.pages.sort((a, b) => a.index - b.index);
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

  RO.jobRunner = { run, cancel, optionsFromSettings };
})();

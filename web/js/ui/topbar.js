/* ── 上部バー：状態表示（進み具合・停止の可能性）と、主ボタン（画面に 1 つ：1-2） ── */
(function () {
  'use strict';
  const RO = window.RO;
  const S = RO.store;
  const { el, icon, clear, duration, clock } = RO.util;

  const STEP_LABEL = {
    waiting: '開始待ち', loading: '読み込み中', orient: 'ページの傾き・向きを確認中', detect: '文字の場所を検出中', classify: '行の向きを判定中', recognize: '文字を認識中', finished: '完了',
  };

  let els = {};
  let tickTimer = null;

  // ── 主ボタンの状態：ラベル・アイコン・動作・押せない理由を 1 か所で決める ──
  function ctaModel() {
    const docs = S.docs();
    const server = S.state.server;
    const job = S.state.job;
    const engine = server.engine;
    const pending = docs.filter((d) => d.status === 'pending');
    const done = docs.filter((d) => d.pages && d.pages.length);
    const retry = docs.filter((d) => d.status === 'failed' || d.status === 'cancelled');
    const review = S.totalReviewCount();
    const ex = RO.exporters.get(S.state.settings.exportFormat) || RO.exporters.get('clipboard');

    if (server.reachable === false) return { label: '接続を待っています', iconName: 'fa-plug-circle-xmark', disabled: true, reason: 'アプリ本体（run.bat）が動いていません' };
    if (!docs.length) return { label: 'ファイルを選ぶ', iconName: 'fa-folder-open', run: RO.intake.openPicker };
    if (job && job.active) return { label: '読み取り中…', iconName: 'fa-spinner fa-spin', disabled: true, reason: '終わると出力できます', split: done.length > 0 };
    if (pending.length) {
      if (engine && !engine.ready) return { label: pending.length + ' 件を読み取る', iconName: 'fa-play', disabled: true, reason: 'OCR エンジンが未準備です（左の表示を確認）' };
      return { label: pending.length + ' 件を読み取る', iconName: 'fa-play', run: () => RO.jobRunner.run(), split: done.length > 0 };
    }
    if (review) return { label: '要確認 ' + review + ' 行を確かめる', iconName: 'fa-magnifying-glass', run: () => RO.lines.nextReview(), split: true, hint: 'F8' };
    if (done.length) return { label: (done.length > 1 ? done.length + ' 件を' : '') + ex.verb, iconName: ex.icon, run: () => RO.exportDocs(ex.id), split: true };
    if (retry.length) return { label: retry.length + ' 件をもう一度読み取る', iconName: 'fa-rotate-right', run: () => retryDocs(retry) };
    return { label: 'ファイルを選ぶ', iconName: 'fa-folder-open', run: RO.intake.openPicker };
  }

  function retryDocs(docs) {
    for (const d of docs) S.updateDoc(d.id, { status: 'pending', error: null, pages: [] });
    RO.jobRunner.run(docs.map((d) => d.id));
  }
  RO.retryDocs = retryDocs;

  function renderCta() {
    const m = ctaModel();
    els.cta.className = 'cta' + (m.split ? ' has-split' : '');
    clear(els.cta).append(icon(m.iconName), el('span', { text: m.label }));
    els.cta.disabled = !!m.disabled;
    els.cta.title = m.disabled ? m.reason : m.label + (m.hint ? '（' + m.hint + '）' : '');
    els.cta.onclick = m.run || null;
    els.split.hidden = !m.split;
    els.reason.textContent = m.disabled ? m.reason : '';
  }

  // ── 保存メニュー（形式を選ぶと実行し、次から主ボタンの既定になる） ──
  function openExportMenu() {
    const menu = els.menu;
    clear(menu);
    for (const ex of RO.exporters.list()) {
      const isDefault = ex.id === S.state.settings.exportFormat;
      menu.append(el('button', { type: 'button', class: isDefault ? 'is-default' : '', onclick: () => { menu.hidden = true; S.setSetting('exportFormat', ex.id); RO.exportDocs(ex.id); } },
        icon(ex.icon), ex.label, el('span', { class: 'hint' })));
    }
    menu.append(el('div', { class: 'menu-sep' }));
    const cur = S.currentDoc();
    menu.append(el('button', {
      type: 'button',
      disabled: !(cur && cur.pages.length),
      onclick: () => { menu.hidden = true; RO.exportDocs('clipboard', [cur]); },
    }, icon('fa-file-circle-check'), '表示中のファイルだけコピー'));
    const r = els.split.getBoundingClientRect();
    menu.style.top = r.bottom + 6 + 'px';
    menu.style.right = window.innerWidth - r.right + 'px';
    menu.hidden = false;
    const first = menu.querySelector('button');
    if (first) first.focus();
  }

  // ── 状態表示 ──
  function jobFraction(snap) {
    if (!snap || !snap.files.length) return 0;
    const p = snap.progress;
    let sum = 0;
    snap.files.forEach((f, i) => {
      if (['done', 'failed', 'cancelled'].includes(f.status)) sum += 1;
      else if (i === p.file_index && f.status === 'running') {
        const pages = f.page_total || 1;
        const stepPart = { loading: 0.05, orient: 0.1, detect: 0.2, classify: 0.3, recognize: 0.3 + 0.7 * (p.total ? p.done / p.total : 0) }[p.step] || 0;
        sum += (f.pages.length + stepPart) / pages;
      }
    });
    return Math.min(1, sum / snap.files.length);
  }

  function setStatus(kind, parts, opts) {
    opts = opts || {};
    els.status.className = 'status' + (kind ? ' is-' + kind : '');
    clear(els.status);
    if (opts.iconName) els.status.append(icon(opts.iconName));
    if (opts.progress !== undefined) {
      const bar = el('div', { class: 'progress' + (opts.progress === null ? ' indeterminate' : ''), role: 'progressbar', 'aria-valuemin': 0, 'aria-valuemax': 100 }, el('i'));
      if (opts.progress !== null) {
        bar.firstChild.style.width = Math.round(opts.progress * 100) + '%';
        bar.setAttribute('aria-valuenow', Math.round(opts.progress * 100));
      }
      els.status.append(bar);
    }
    const text = parts.filter(Boolean).join('・');
    els.status.append(el('span', { class: 'status-text', text, title: text }));
    if (opts.cancel) els.status.append(el('button', { type: 'button', class: 'btn small', onclick: RO.jobRunner.cancel, title: '区切りのよいところで止めます' }, icon('fa-stop'), '中止'));
  }

  function renderStatus() {
    const server = S.state.server;
    const job = S.state.job;
    if (server.reachable === null) return setStatus('', ['アプリ本体に接続しています…'], { iconName: 'fa-spinner fa-spin' });
    if (server.reachable === false) return setStatus('fail', ['アプリ本体に接続できません（run.bat を起動してください。3 秒ごとに再接続します）'], { iconName: 'fa-plug-circle-xmark' });
    if (job && job.active) {
      const elapsed = duration(Date.now() - job.startedAt);
      if (job.sending || !job.snapshot) return setStatus('', ['ファイルを送っています', '経過 ' + elapsed], { progress: null });
      const snap = job.snapshot;
      const p = snap.progress;
      if (snap.state === 'queued') return setStatus('', ['開始待ち（前の読み取り ' + snap.queue_ahead + ' 件が終わると始まります）', '経過 ' + elapsed], { progress: null, cancel: true });
      if (snap.state === 'cancelling') return setStatus('warn', ['中止処理中（区切りのよいところで止めます）', '経過 ' + elapsed], { progress: null });
      const files = snap.files.length;
      const f = snap.files[p.file_index] || {};
      const pageText = f.page_total > 1 ? (p.page_index + 1) + ' / ' + f.page_total + ' 頁' : '';
      const stepText = STEP_LABEL[p.step] + (p.step === 'recognize' && p.total ? ' ' + Math.min(p.done, p.total) + ' / ' + p.total + ' 行' : '');
      const frac = jobFraction(snap);
      if (job.stalled) {
        return setStatus('warn', [clock(job.stalledSince) + ' から進捗が更新されていません。大きな画像では時間がかかることがあります。止まっている可能性もあります', '経過 ' + elapsed], { progress: frac, cancel: true, iconName: 'fa-hourglass-half' });
      }
      if (job.commError) return setStatus('warn', ['応答を確認しています（' + job.commError + '）', '経過 ' + elapsed], { progress: frac, cancel: true });
      return setStatus('', [(p.file_index + 1) + ' / ' + files + ' 件', f.name, pageText, stepText, Math.round(frac * 100) + '%', '経過 ' + elapsed], { progress: frac, cancel: true });
    }
    if (server.engine && !server.engine.ready) return setStatus('warn', ['OCR エンジン未準備：' + server.engine.reason], { iconName: 'fa-triangle-exclamation' });
    if (job && job.result) {
      const r = job.result;
      const review = S.totalReviewCount();
      const parts = [r.done + ' 件完了'];
      if (r.failed) parts.push('失敗 ' + r.failed + ' 件');
      if (r.cancelled) parts.push('中止 ' + r.cancelled + ' 件');
      parts.push(review ? '要確認 ' + review + ' 行' : '要確認なし');
      parts.push(duration(r.finishedAt - r.startedAt) + '（' + clock(r.finishedAt).slice(0, 5) + ' 終了）');
      return setStatus(r.failed ? 'warn' : '', parts, { iconName: r.failed ? 'fa-triangle-exclamation' : 'fa-circle-check' });
    }
    return setStatus('', ['準備完了：' + (server.engine ? server.engine.name : '')], { iconName: 'fa-circle-check' });
  }

  function render() {
    renderStatus();
    renderCta();
    const active = S.state.job && S.state.job.active;
    if (active && !tickTimer) tickTimer = setInterval(renderStatus, 1000);
    if (!active && tickTimer) { clearInterval(tickTimer); tickTimer = null; }
  }

  function init() {
    els = {
      status: document.getElementById('status'),
      cta: document.getElementById('cta'),
      split: document.getElementById('cta-split'),
      reason: document.getElementById('cta-reason'),
      menu: document.getElementById('export-menu'),
      more: document.getElementById('more-btn'),
      moreMenu: document.getElementById('more-menu'),
    };
    els.split.addEventListener('click', (e) => { e.stopPropagation(); els.menu.hidden ? openExportMenu() : (els.menu.hidden = true); });
    els.more.addEventListener('click', (e) => {
      e.stopPropagation();
      const r = els.more.getBoundingClientRect();
      els.moreMenu.style.top = r.bottom + 6 + 'px';
      els.moreMenu.style.right = window.innerWidth - r.right + 'px';
      els.moreMenu.hidden = !els.moreMenu.hidden;
    });
    document.addEventListener('click', () => { els.menu.hidden = true; els.moreMenu.hidden = true; });
    document.addEventListener('keydown', (e) => { if (e.key === 'Escape') { els.menu.hidden = true; els.moreMenu.hidden = true; } });
    ['docs:changed', 'doc:updated', 'server:changed', 'job:changed', 'line:edited', 'settings:changed', 'docs:refresh'].forEach((ev) => RO.bus.on(ev, render));
    render();
  }

  RO.topbar = { init, render };
})();

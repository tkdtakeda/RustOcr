/* ── 起動：部品を順に組み立てる。依存は store / bus 経由の一方向。 ── */
(function () {
  'use strict';
  const RO = window.RO;
  const S = RO.store;

  function applyDensity() {
    document.documentElement.dataset.density = S.state.settings.density || 'standard';
  }

  function boot() {
    applyDensity();
    RO.bus.on('settings:changed', ({ key }) => { if (key === 'density' || key === '*') applyDensity(); });

    RO.intake.init();
    RO.topbar.init();
    RO.rail.init();
    RO.emptyStage.init();
    RO.filesPane.init();
    RO.viewer.init();
    RO.lines.init();
    RO.help.init();

    document.getElementById('help-btn').addEventListener('click', () => RO.help.open());
    document.getElementById('quit-btn').addEventListener('click', async () => {
      try {
        await RO.api.shutdown();
        document.body.innerHTML = '<p style="padding:40px;font-size:16px">アプリを終了しました。このタブは閉じてかまいません。もう一度使うときは run.bat を起動してください。</p>';
      } catch (e) {
        RO.bus.emit('toast', { kind: 'fail', text: e.message });
      }
    });

    // ページの切り替え（PageUp / PageDown）
    document.addEventListener('keydown', (e) => {
      if (e.target.matches && e.target.matches('input, textarea, select')) return;
      const d = S.currentDoc();
      if (!d) return;
      const total = d.pageTotal || d.pages.length;
      if (e.key === 'PageDown' && S.state.currentPage < total - 1) { e.preventDefault(); S.selectPage(S.state.currentPage + 1); }
      if (e.key === 'PageUp' && S.state.currentPage > 0) { e.preventDefault(); S.selectPage(S.state.currentPage - 1); }
    });

    // 結果は画面の中だけにあるので、閉じる前に確かめる
    window.addEventListener('beforeunload', (e) => {
      if (S.docs().some((d) => d.pages.length)) { e.preventDefault(); e.returnValue = ''; }
    });

    RO.checkServer();
  }

  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', boot);
  else boot();
})();

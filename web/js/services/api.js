/* ── API：アプリ本体（Rust）との通信だけを受け持つ ── */
(function () {
  'use strict';
  const RO = window.RO;

  async function request(path, init) {
    let res;
    try {
      res = await fetch(path, Object.assign({ cache: 'no-store' }, init));
    } catch (e) {
      const err = new Error('アプリ本体に接続できません（run.bat で起動しているか確認してください）');
      err.network = true;
      throw err;
    }
    const body = await res.json().catch(() => ({}));
    if (!res.ok) throw new Error(body.error || 'エラーが起きました（HTTP ' + res.status + '）');
    return body;
  }

  RO.api = {
    status: () => request('/api/status'),
    job: (id) => request('/api/jobs/' + id),
    cancel: (id) => request('/api/jobs/' + id + '/cancel', { method: 'POST' }),
    shutdown: () => request('/api/shutdown', { method: 'POST' }),
    createJob(files, options) {
      const fd = new FormData();
      fd.append('options', JSON.stringify(options));
      for (const f of files) fd.append('file', f.blob, f.name);
      return request('/api/jobs', { method: 'POST', body: fd });
    },
    pageImageUrl: (jobId, fileIndex, page) => '/api/jobs/' + jobId + '/files/' + fileIndex + '/pages/' + page + '/image',
  };

  /** 起動時と、つながらないときに状態を確かめる。 */
  async function checkServer() {
    try {
      const s = await RO.api.status();
      RO.store.setServer({ reachable: true, engine: s.engine, formats: s.formats, defaults: s.defaults, version: s.version });
    } catch (e) {
      RO.store.setServer({ reachable: false, error: e.message });
      setTimeout(checkServer, 3000);
    }
  }
  RO.checkServer = checkServer;
})();

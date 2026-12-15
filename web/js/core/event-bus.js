/* ── EventBus：部品どうしは購読と通知でつなぐ（基本設計 9） ── */
(function () {
  'use strict';
  const handlers = new Map();
  window.RO.bus = {
    on(name, fn) {
      if (!handlers.has(name)) handlers.set(name, new Set());
      handlers.get(name).add(fn);
      return () => handlers.get(name).delete(fn);
    },
    emit(name, payload) {
      const set = handlers.get(name);
      if (!set) return;
      for (const fn of Array.from(set)) {
        try { fn(payload); } catch (e) { console.error('[bus] ' + name, e); }
      }
    },
  };
})();

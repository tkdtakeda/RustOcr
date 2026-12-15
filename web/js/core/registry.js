/* ── 登録簿：「仲間を足していくもの」は登録するだけで追加できる（開放閉鎖の原則）
   例：RO.exporters.register({ id, label, icon, run(docs, ctx) })
       RO.textFilters.register({ id, label, hint, defaultOn, apply(text) })
       RO.panels.register({ id, label, icon, order, render(body) })
       RO.helpChapters.register({ id, group, title, order, render() }) */
(function () {
  'use strict';
  function createRegistry(kind) {
    const items = new Map();
    return {
      kind,
      register(item) {
        if (!item || !item.id) throw new Error(kind + '：id がありません');
        items.set(item.id, item);
        return item;
      },
      get(id) { return items.get(id); },
      list() {
        return Array.from(items.values()).sort((a, b) => (a.order || 0) - (b.order || 0));
      },
    };
  }
  window.RO.createRegistry = createRegistry;
  window.RO.exporters = createRegistry('出力形式');
  window.RO.textFilters = createRegistry('表記の補正');
  window.RO.panels = createRegistry('脇のパネル');
  window.RO.helpChapters = createRegistry('取扱説明書の章');
  window.RO.sampleSets = createRegistry('サンプル');
})();

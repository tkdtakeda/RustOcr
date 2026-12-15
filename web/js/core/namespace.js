/* ── 名前空間と小さな道具 ──
   すべての部品は window.RO の下に登録する（ES モジュールは使わない：基本設計 2）。 */
(function () {
  'use strict';
  const RO = (window.RO = window.RO || {});

  RO.util = {
    /** 要素を作る。attrs の on* はイベント、class/text/html は特別扱い。 */
    el(tag, attrs, ...children) {
      const e = document.createElement(tag);
      for (const [k, v] of Object.entries(attrs || {})) {
        if (v === undefined || v === null || v === false) continue;
        if (k === 'class') e.className = v;
        else if (k === 'text') e.textContent = v;
        else if (k === 'html') e.innerHTML = v;
        else if (k === 'dataset') Object.assign(e.dataset, v);
        else if (k.startsWith('on') && typeof v === 'function') e.addEventListener(k.slice(2), v);
        else if (v === true) e.setAttribute(k, '');
        else e.setAttribute(k, v);
      }
      for (const c of children.flat()) {
        if (c === null || c === undefined || c === false) continue;
        e.append(c instanceof Node ? c : document.createTextNode(String(c)));
      }
      return e;
    },
    icon(name, extra) {
      const i = document.createElement('i');
      // 「fa-regular fa-circle」のように書体を指定していなければ fa-solid を付ける（「fa-spinner fa-spin」も solid）
      const hasStyle = /(^|\s)fa-(solid|regular|brands)(\s|$)/.test(name);
      i.className = (hasStyle ? '' : 'fa-solid ') + name + (extra ? ' ' + extra : '');
      i.setAttribute('aria-hidden', 'true');
      return i;
    },
    $(sel, root) { return (root || document).querySelector(sel); },
    $$(sel, root) { return Array.from((root || document).querySelectorAll(sel)); },
    clear(e) { while (e.firstChild) e.removeChild(e.firstChild); return e; },
    /** 数を 3 桁区切りに */
    num(n) { return Number(n || 0).toLocaleString('ja-JP'); },
    bytes(n) {
      if (n < 1024) return n + ' B';
      if (n < 1024 * 1024) return (n / 1024).toFixed(0) + ' KB';
      return (n / 1024 / 1024).toFixed(1) + ' MB';
    },
    /** 経過時間を mm:ss に */
    duration(ms) {
      const s = Math.max(0, Math.round(ms / 1000));
      return String(Math.floor(s / 60)).padStart(2, '0') + ':' + String(s % 60).padStart(2, '0');
    },
    clock(ms) {
      const d = new Date(ms);
      return [d.getHours(), d.getMinutes(), d.getSeconds()].map((v) => String(v).padStart(2, '0')).join(':');
    },
    dateTime(ms) {
      const d = new Date(ms);
      return (d.getMonth() + 1) + '/' + d.getDate() + ' ' + RO.util.clock(ms).slice(0, 5);
    },
    ext(name) {
      const m = /\.([^.]+)$/.exec(name || '');
      return m ? m[1].toLowerCase() : '';
    },
    /** 反映の合図：その場で短く光らせる */
    flash(e) {
      if (!e) return;
      e.classList.remove('flash');
      void e.offsetWidth;
      e.classList.add('flash');
    },
    uid(prefix) {
      return (prefix || 'id') + '-' + Date.now().toString(36) + '-' + Math.random().toString(36).slice(2, 7);
    },
    /** 全角英数・記号を半角に、ひらがなをカタカナにそろえて比較用にする */
    fold(s) {
      return String(s || '')
        .replace(/[！-～]/g, (c) => String.fromCharCode(c.charCodeAt(0) - 0xfee0))
        .replace(/[ぁ-ゖ]/g, (c) => String.fromCharCode(c.charCodeAt(0) + 0x60))
        .toLowerCase();
    },
    downloadBlob(blob, name) {
      const a = document.createElement('a');
      a.href = URL.createObjectURL(blob);
      a.download = name;
      document.body.append(a);
      a.click();
      setTimeout(() => { URL.revokeObjectURL(a.href); a.remove(); }, 1000);
    },
    safeFileName(s) {
      return String(s).replace(/[\\/:*?"<>|]+/g, '_');
    },
  };
})();

/* 画面を実際に動かして確かめるスクリプト（本体とは別）。
   使い方：アプリを起動してから
     node tests/e2e.js [http://127.0.0.1:8765/] [画面写真の保存先フォルダ]
   必要なもの：Node.js と Playwright（npm i -D playwright） */
const { chromium } = require('playwright');
const path = require('path');
const fs = require('fs');

const BASE = process.argv[2] || 'http://127.0.0.1:8765/';
const SHOTS = process.argv[3] || path.join(__dirname, 'screenshots');
fs.mkdirSync(SHOTS, { recursive: true });

let failed = 0;
function check(ok, label) {
  console.log((ok ? '  ok   ' : '  NG   ') + label);
  if (!ok) failed++;
}

(async () => {
  const browser = await chromium.launch();
  const ctx = await browser.newContext({ viewport: { width: 1366, height: 768 }, acceptDownloads: true, permissions: ['clipboard-read', 'clipboard-write'] });
  const page = await ctx.newPage();
  const errors = [];
  page.on('pageerror', (e) => errors.push(e.message));
  page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
  const shot = (name) => page.screenshot({ path: path.join(SHOTS, name + '.png') });
  const state = () => page.evaluate(() => {
    const S = window.RO.store;
    return S.docs().map((d) => ({ name: d.name, status: d.status, pages: d.pages.map((p) => ({ source: p.source, rotation: p.rotation, rotationOrigin: p.rotationOrigin, skew: p.skew, deskewState: p.deskewState, lines: p.lines.map((l) => l.text), scores: p.lines.map((l) => l.score) })), review: S.reviewCount(d) }));
  });

  console.log('1. 起動');
  await page.goto(BASE);
  await page.waitForFunction(() => document.getElementById('status').textContent.includes('準備完了'), null, { timeout: 15000 });
  check(await page.isVisible('.empty-card'), '何も入れていないときは受け取り場所が出る');
  check((await page.textContent('#cta')).includes('ファイルを選ぶ'), '主ボタンは「ファイルを選ぶ」');
  check(errors.length === 0, '読み込み時に JS のエラーが無い' + (errors.length ? '：' + errors.join(' | ') : ''));
  await shot('01-empty');

  console.log('2. サンプルを読み込む');
  await page.click('text=まずはサンプルで試す');
  await page.waitForFunction(() => window.RO.store.docs().length === 11, null, { timeout: 10000 });
  check(true, 'サンプル 11 件が入った');
  check((await page.textContent('#cta')).includes('11 件を読み取る'), '主ボタンが「11 件を読み取る」に変わる');
  check(await page.isVisible('#files-pane'), '複数件なのでファイル一覧が開いている');
  await shot('02-loaded');

  console.log('3. 読み取る');
  await page.click('#cta');
  await page.waitForFunction(() => document.getElementById('status').textContent.includes('経過'), null, { timeout: 10000 });
  await page.waitForTimeout(1500);
  await shot('03-running');
  check(/件・/.test(await page.textContent('#status')), '読み取り中は件数・工程・経過を表示');
  await page.waitForFunction(() => window.RO.store.state.job && !window.RO.store.state.job.active, null, { timeout: 300000 });
  const docs = await state();
  for (const d of docs) {
    const lines = d.pages.reduce((a, p) => a + p.lines.length, 0);
    check(d.status === 'done' && lines > 0, d.name + '：' + d.status + '・' + d.pages.length + ' 頁・' + lines + ' 行・要確認 ' + d.review);
  }
  const byName = Object.fromEntries(docs.map((d) => [d.name, d]));
  check(byName['text-layer.pdf'].pages.every((p) => p.source === 'pdf-text'), '文字データ入り PDF は OCR せずに取り出す');
  check(byName['vertical.png'].pages[0].lines[0].startsWith('吾輩'), '縦書きは右の列から読む：' + byName['vertical.png'].pages[0].lines[0]);
  check(byName['upside-down.png'].pages[0].lines[0].includes('お知らせ'), '逆さまのスキャンも上から読む：' + byName['upside-down.png'].pages[0].lines[0]);
  const side = byName['sideways.png'].pages[0];
  check(side.rotation === 270 && side.rotationOrigin === 'auto' && side.lines[0].includes('見積書'), '横向きのスキャンは自動で正しい向きに直して読む：' + side.rotation + '°・' + side.lines[0]);
  const skewed = byName['skewed.png'].pages[0];
  check(skewed.deskewState === 'corrected' && Math.abs(Math.abs(skewed.skew) - 5) < 0.5, '傾いたスキャンは傾きを推定して直す：' + skewed.skew);
  check(skewed.lines.slice(0, 6).join('/') === '御見積書/No./項目/数量/単位/金額', '傾きを直すと、表の行の読む順が崩れない：' + skewed.lines.slice(0, 6).join('/'));
  check(['level', 'off'].includes(byName['invoice.png'].pages[0].deskewState) && byName['invoice.png'].pages[0].skew === null, 'まっすぐなページは直さない');
  check(byName['vertical.png'].pages[0].rotation === 0, '縦書きのページは横向きと取り違えて回さない');
  check(byName['invoice.png'].pages[0].lines.some((t) => t.includes('コピー用紙')), '長音の補正が効いている（コピー用紙）');
  check(!docs.some((d) => d.pages.some((p) => p.lines.some((t) => /[请议单额]/.test(t)))), '簡体字を日本の字体に直している（請・議・単・額）');
  for (const d of docs) console.log('     ' + d.name + ' → ' + d.pages.map((p) => p.lines.join(' / ')).join(' ‖ ').slice(0, 160));
  await page.click('.file-row:has-text("invoice.png")');
  await page.waitForTimeout(300);
  await shot('04-done-invoice');

  console.log('3b. 向きを変えて読み直す');
  await page.click('.file-row:has-text("sideways.png")');
  await page.waitForTimeout(200);
  check(await page.isVisible('#viewer-pane .badge:has-text("自動で左に 90°")'), '自動で回したページには「自動で左に 90°」の札が出る');
  await shot('03b-sideways');
  await page.click('.file-row:has-text("skewed.png")');
  await page.waitForTimeout(200);
  check(await page.isVisible('#viewer-pane button.badge:has-text("傾き")'), '傾きを直したページには「傾き ○° を補正」の札が出る');
  await shot('03a-skewed');
  await page.click('#viewer-pane button.badge:has-text("傾き")');
  await page.waitForFunction(() => window.RO.store.state.job && !window.RO.store.state.job.active && window.RO.store.currentPageData().deskewState === 'disabled', null, { timeout: 60000 });
  check(await page.isVisible('#viewer-pane button.badge:has-text("傾き補正なし")'), '札を押すと、傾きを直さずに読み直す（札は「傾き補正なし」に変わる）');
  await page.click('.toast:has-text("傾きを直さずに") button:has-text("元に戻す")');
  await page.waitForTimeout(200);
  check(await page.evaluate(() => window.RO.store.currentPageData().deskewState === 'corrected'), '「元に戻す」で、傾きを直した結果に戻る');
  await page.click('.file-row:has-text("text-layer.pdf")');
  await page.waitForTimeout(200);
  check(await page.isDisabled('#viewer-pane button[aria-label="右に回して読み直す"]'), 'PDF の文字データのページは回転ボタンが使えない（理由付き）');
  await page.click('.file-row:has-text("invoice.png")');
  await page.waitForTimeout(200);
  const before = await page.evaluate(() => { const p = window.RO.store.currentPageData(); return { w: p.width, h: p.height, n: p.lines.length }; });
  await page.click('#viewer-pane button[aria-label="右に回して読み直す"]');
  await page.waitForSelector('.page-busy', { timeout: 5000 }).catch(() => {});
  await page.waitForFunction(() => window.RO.store.state.job && !window.RO.store.state.job.active, null, { timeout: 60000 });
  await page.waitForTimeout(200);
  const after = await page.evaluate(() => { const p = window.RO.store.currentPageData(); return { w: p.width, h: p.height, r: p.rotation, o: p.rotationOrigin, n: p.lines.length, busy: !!document.querySelector('.page-busy') }; });
  check(after.w === before.h && after.h === before.w && after.r === 90 && after.o === 'manual' && !after.busy, '右に回すと、そのページだけ 90° 回して読み直す（' + before.w + '×' + before.h + ' → ' + after.w + '×' + after.h + '）');
  check(await page.isVisible('.toast:has-text("読み直しました")'), '読み直したことを通知する');
  await shot('03c-rotated');
  await page.click('.toast:has-text("読み直しました") button:has-text("元に戻す")');
  await page.waitForTimeout(200);
  const undone = await page.evaluate(() => { const p = window.RO.store.currentPageData(); return { w: p.width, r: p.rotation, n: p.lines.length }; });
  check(undone.w === before.w && undone.r === 0 && undone.n === before.n, '「元に戻す」で前の結果に戻る');
  const others = await state();
  check(others.filter((d) => d.status === 'done').length === 11, 'ほかの文書の結果はそのまま');

  console.log('4. 要確認を確かめて直す');
  const reviewBefore = await page.evaluate(() => window.RO.store.totalReviewCount());
  if (reviewBefore > 0) {
    check((await page.textContent('#cta')).includes('要確認'), '要確認があるときは主ボタンが「要確認 N 行を確かめる」');
    await page.click('#cta');
    await page.waitForTimeout(300);
    await page.keyboard.press('Enter');
    await page.waitForSelector('.line-edit');
    await page.keyboard.type('直した文字');
    await page.keyboard.press('Escape');
    check(!(await page.$('.line-edit')), 'Esc で直すのをやめる');
    await page.keyboard.press('F8');
    await page.waitForTimeout(200);
    await page.keyboard.press('Enter');
    await page.waitForSelector('.line-edit');
    await page.fill('.line-edit', 'テストで直した行');
    await page.keyboard.press('Enter');
    await page.waitForTimeout(200);
    check(await page.isVisible('.line .badge:has-text("修正済み")'), 'Enter で確定すると「修正済み」の札が付く');
    const reviewAfter = await page.evaluate(() => window.RO.store.totalReviewCount());
    check(reviewAfter < reviewBefore, '要確認の数が減る（' + reviewBefore + ' → ' + reviewAfter + '）');
    await shot('05-review');
  } else {
    console.log('  （要確認の行なし：手順 4 は省略）');
  }

  console.log('5. 出力');
  await page.click('.file-row:has-text("table.png")');
  await page.click('.seg button:has-text("全文")');
  await page.waitForTimeout(200);
  check(await page.isVisible('.fulltext'), '全文に切り替えられる');
  await shot('06-fulltext');
  await page.click('.seg button:has-text("行ごと")');
  // 要確認を全部確認済みにして、主ボタンを出力に変える
  await page.evaluate(() => { const S = window.RO.store; for (const d of S.docs()) for (const p of d.pages) for (const l of p.lines) l.reviewed = true; window.RO.bus.emit('docs:refresh'); });
  await page.waitForTimeout(200);
  check((await page.textContent('#cta')).includes('コピー'), '要確認が無くなると主ボタンが出力になる：' + (await page.textContent('#cta')).trim());
  await page.click('#cta-split');
  const [download] = await Promise.all([page.waitForEvent('download'), page.click('#export-menu button:has-text(".txt")')]);
  // 注：ヘッドレスのブラウザは日本語のファイル名を「download」にすることがあるため、中身で確かめる
  const txt = fs.readFileSync(await download.path(), 'utf8');
  check(txt.includes('■ invoice.png') && txt.includes('請求書'), 'テキストで保存できる（' + download.suggestedFilename() + '・' + txt.length + ' 文字）');
  check((await page.textContent('#cta')).includes('.txt'), '選んだ形式が主ボタンの既定になる');
  const [csv] = await Promise.all([page.waitForEvent('download'), (async () => { await page.click('#cta-split'); await page.click('#export-menu button:has-text("CSV")'); })()]);
  const csvText = fs.readFileSync(await csv.path(), 'utf8');
  check(csvText.charCodeAt(0) === 0xfeff && csvText.includes('確からしさ'), 'CSV は Excel 向け（BOM 付き・見出しあり）');

  console.log('6. パネルと説明書');
  await page.click('.rail button[title="読み取り設定"]');
  await page.waitForSelector('#side-panel:not([hidden])');
  await shot('07-settings');
  await page.selectOption('#side-panel select >> nth=0', 'precise');
  check(await page.evaluate(() => window.RO.store.state.settings.quality === 'precise'), '設定を変えると保存される');
  await page.click('.rail button[title="読み取り設定"]');
  await page.keyboard.press('F1');
  await page.waitForSelector('#help:not([hidden])');
  check((await page.textContent('#help .chapter h2')).length > 0, '取扱説明書が開く（F1）');
  await page.click('.file-row:has-text("invoice.png")');
  check(!(await page.isHidden('#help')), '説明書を開いたままでも、ほかを操作できる');
  await shot('08-help');
  await page.keyboard.press('F1');

  console.log('7. サンプルだけを消す');
  await page.setInputFiles('input[type=file]', []).catch(() => {});
  await page.evaluate(() => window.RO.store.addDocs([new File([new Uint8Array([137, 80, 78, 71])], '自分の画像.png', { type: 'image/png' })]));
  await page.click('.rail button[title="サンプルデータ"]');
  await page.click('#side-panel button:has-text("サンプルだけを消す")');
  const left = await page.evaluate(() => window.RO.store.docs().map((d) => d.name));
  check(left.length === 1 && left[0] === '自分の画像.png', 'サンプルだけが消え、自分のファイルは残る');
  await page.click('.toast button:has-text("元に戻す")');
  check((await page.evaluate(() => window.RO.store.docs().length)) === 12, '「元に戻す」で戻せる（サンプル 11 件＋自分のファイル）');

  console.log('8. 狭い画面');
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.waitForTimeout(300);
  const overflow = await page.evaluate(() => document.documentElement.scrollHeight > window.innerHeight || document.documentElement.scrollWidth > window.innerWidth);
  check(!overflow, 'ページ全体はスクロールしない（1280×720）');
  await shot('09-1280');

  check(errors.length === 0, 'コンソールにエラーが出ない' + (errors.length ? '：' + errors.join(' | ') : ''));
  await browser.close();
  console.log(failed ? '\n失敗 ' + failed + ' 件' : '\nすべて成功');
  process.exit(failed ? 1 : 0);
})().catch((e) => { console.error(e); process.exit(2); });

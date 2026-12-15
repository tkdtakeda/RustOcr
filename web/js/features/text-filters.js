/* ── 表記の補正：読み取った文字に後から当てる小さな直し。登録するだけで設定に並ぶ。
   元の文字（orig）は残すので、切り替えるといつでも元に戻る。 */
(function () {
  'use strict';
  const RO = window.RO;
  const S = RO.store;
  const KATA = '゠-ヿㇰ-ㇿｦ-ﾟ';
  const COUNTERS = 'つ枚式本個台件回冊部人杯覧番緒方度般同切括層定連時気斉日致律体';

  // 簡体字（日本では使わない字体）を日本の字体にする。OCR のモデルが中国語と共通のため、似た字を簡体字で読むことがある。
  // 「机」「后」のように日本語でも使う字は入れない。
  const SIMPLIFIED = '请請议議单単额額证証计計话話说説门門车車东東书書长長时時间間动動业業发発对対经経济済实実现現关関电電开開线線认認读読页頁处処务務员員应応达達报報价価质質设設备備记記课課费費货貨贷貸资資账帳总総结結给給运運输輸进進还還过過选選连連际際险険产産广広乐楽买買卖売赁賃场場规規则則见見观観视視览覧讲講论論让譲谢謝调調谈談户戸齐斉码碼网網络絡图図气気问問题題验験样様种種类類专専从従众衆优優习習闭閉闻聞闲閑阅閲队隊阳陽阴陰陈陳难難鸡鶏马馬鱼魚鸟鳥龙竜头頭紧緊级級纸紙约約红紅组組细細织織终終绍紹统統继継续続绿緑编編缘縁转転轮輪软軟辆両边辺钱銭铁鉄银銀错錯键鍵镜鏡阶階顺順须須领領频頻颜顔风風飞飛饭飯馆館驾駕营営张張态態权権举挙欢歓爱愛亲親农農华華汉漢语語译訳词詞识識试試该該详詳误誤访訪评評订訂讯訊询詢补補';
  const SIMPLIFIED_MAP = new Map();
  for (let i = 0; i < SIMPLIFIED.length; i += 2) SIMPLIFIED_MAP.set(SIMPLIFIED[i], SIMPLIFIED[i + 1]);
  const SIMPLIFIED_RE = new RegExp('[' + Array.from(SIMPLIFIED_MAP.keys()).join('') + ']', 'g');

  RO.textFilters.register({
    id: 'japaneseGlyphs',
    order: 5,
    label: '中国語の簡体字を日本の字体にする',
    hint: '例：会议室 → 会議室、请求書 → 請求書（日本では使わない字体だけを直します）',
    defaultOn: true,
    apply: (t) => t.replace(SIMPLIFIED_RE, (c) => SIMPLIFIED_MAP.get(c)),
  });

  RO.textFilters.register({
    id: 'choon',
    order: 10,
    label: 'カタカナの間の「一」「－」を長音「ー」にする',
    hint: '例：コピ一用紙 → コピー用紙（OCR が漢字の「一」と読み違えやすいため）',
    defaultOn: true,
    // 「セット一式」「ページ一覧」のように、数の「一」として使われやすい字が続く場合は直さない
    apply: (t) => t.replace(new RegExp('([' + KATA + '])[一－‐―−](?![' + COUNTERS + '])', 'g'), '$1ー'),
  });

  RO.textFilters.register({
    id: 'halfwidthAlnum',
    order: 20,
    label: '全角の英数字・記号を半角にする',
    hint: '例：ＡＢＣ１２３ → ABC123（全角スペースはそのまま）',
    defaultOn: false,
    apply: (t) => t.replace(/[！-～]/g, (c) => String.fromCharCode(c.charCodeAt(0) - 0xfee0)),
  });

  RO.textFilters.register({
    id: 'yen',
    order: 30,
    label: '「￥」を「¥」にそろえる',
    hint: '金額の表記をそろえるとき',
    defaultOn: false,
    apply: (t) => t.replace(/￥/g, '¥'),
  });

  function enabled(f) {
    const v = (S.state.settings.filters || {})[f.id];
    return v === undefined ? !!f.defaultOn : !!v;
  }

  RO.isFilterOn = enabled;
  RO.applyTextFilters = function (text) {
    let t = text;
    for (const f of RO.textFilters.list()) if (enabled(f)) t = f.apply(t);
    return t;
  };

  // 補正の設定が変わったら、利用者が直していない行に当て直す
  RO.bus.on('settings:changed', ({ key }) => {
    if (key !== 'filters' && key !== '*') return;
    for (const d of S.docs()) for (const p of d.pages) for (const l of p.lines) if (!l.edited) l.text = RO.applyTextFilters(l.orig);
    RO.bus.emit('docs:refresh');
  });
})();

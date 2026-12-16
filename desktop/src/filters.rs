//! 表記の補正：読み取った文字に後から当てる小さな直し（ブラウザ版の text-filters.js と同じ）。
//!
//! 元の読み取り結果（orig）は残すので、設定を切り替えるといつでも元に戻る。補正を足すときは `ALL` に 1 つ足す。

use crate::settings::Settings;

/// 表記の補正 1 つ。
pub struct TextFilter {
    pub id: &'static str,
    pub label: &'static str,
    pub hint: &'static str,
    pub default_on: bool,
    pub apply: fn(&str) -> String,
}

pub const ALL: [TextFilter; 4] = [
    TextFilter {
        id: "japaneseGlyphs",
        label: "中国語の簡体字を日本の字体にする",
        hint: "例：会议室 → 会議室、请求書 → 請求書（日本では使わない字体だけを直します）",
        default_on: true,
        apply: japanese_glyphs,
    },
    TextFilter {
        id: "choon",
        label: "カタカナの間の「一」「－」を長音「ー」にする",
        hint: "例：コピ一用紙 → コピー用紙（OCR が漢字の「一」と読み違えやすいため）",
        default_on: true,
        apply: choon,
    },
    TextFilter {
        id: "halfwidthAlnum",
        label: "全角の英数字・記号を半角にする",
        hint: "例：ＡＢＣ１２３ → ABC123（全角スペースはそのまま）",
        default_on: false,
        apply: halfwidth_alnum,
    },
    TextFilter {
        id: "yen",
        label: "「￥」を「¥」にそろえる",
        hint: "金額の表記をそろえるとき",
        default_on: false,
        apply: yen,
    },
];

pub fn find(id: &str) -> Option<&'static TextFilter> {
    ALL.iter().find(|f| f.id == id)
}

/// 設定で使うことにした補正を、順に当てる。
pub fn apply_all(text: &str, settings: &Settings) -> String {
    let mut t = text.to_string();
    for f in ALL.iter().filter(|f| settings.filter_on(f.id, f.default_on)) {
        t = (f.apply)(&t);
    }
    t
}

/// 簡体字（日本では使わない字体）と日本の字体の組。「机」「后」のように日本語でも使う字は入れない。
const SIMPLIFIED: &str = "请請议議单単额額证証计計话話说説门門车車东東书書长長时時间間动動业業发発对対经経济済实実现現关関电電开開线線认認读読页頁处処务務员員应応达達报報价価质質设設备備记記课課费費货貨贷貸资資账帳总総结結给給运運输輸进進还還过過选選连連际際险険产産广広乐楽买買卖売赁賃场場规規则則见見观観视視览覧讲講论論让譲谢謝调調谈談户戸齐斉码碼网網络絡图図气気问問题題验験样様种種类類专専从従众衆优優习習闭閉闻聞闲閑阅閲队隊阳陽阴陰陈陳难難鸡鶏马馬鱼魚鸟鳥龙竜头頭紧緊级級纸紙约約红紅组組细細织織终終绍紹统統继継续続绿緑编編缘縁转転轮輪软軟辆両边辺钱銭铁鉄银銀错錯键鍵镜鏡阶階顺順须須领領频頻颜顔风風飞飛饭飯馆館驾駕营営张張态態权権举挙欢歓爱愛亲親农農华華汉漢语語译訳词詞识識试試该該详詳误誤访訪评評订訂讯訊询詢补補";

fn japanese_glyphs(text: &str) -> String {
    let pairs: Vec<char> = SIMPLIFIED.chars().collect();
    text.chars()
        .map(|c| pairs.chunks(2).find(|p| p[0] == c).map_or(c, |p| p[1]))
        .collect()
}

fn is_katakana(c: char) -> bool {
    matches!(c, '゠'..='ヿ' | 'ㇰ'..='ㇿ' | 'ｦ'..='ﾟ')
}

/// 数の「一」として使われやすい字（「セット一式」「ページ一覧」）。これが続くときは長音にしない。
const COUNTERS: &str = "つ枚式本個台件回冊部人杯覧番緒方度般同切括層定連時気斉日致律体";

fn choon(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    chars
        .iter()
        .enumerate()
        .map(|(i, &c)| {
            let dash = matches!(c, '一' | '－' | '‐' | '―' | '−');
            let after_kata = i > 0 && is_katakana(chars[i - 1]);
            let counter_follows = chars.get(i + 1).is_some_and(|n| COUNTERS.contains(*n));
            if dash && after_kata && !counter_follows { 'ー' } else { c }
        })
        .collect()
}

fn halfwidth_alnum(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '！'..='～' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
            _ => c,
        })
        .collect()
}

fn yen(text: &str) -> String {
    text.replace('￥', "¥")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_filter_does_its_job() {
        assert_eq!(japanese_glyphs("会议室の请求書"), "会議室の請求書");
        assert_eq!(choon("コピ一用紙"), "コピー用紙");
        assert_eq!(choon("セット一式・ページ一覧"), "セット一式・ページ一覧");
        assert_eq!(choon("一番"), "一番");
        assert_eq!(halfwidth_alnum("ＡＢＣ１２３　（税）"), "ABC123　(税)");
        assert_eq!(yen("￥1,000"), "¥1,000");
    }

    #[test]
    fn settings_choose_the_filters() {
        let mut s = Settings::default();
        assert_eq!(apply_all("コピ一 ＡＢ ￥5", &s), "コピー ＡＢ ￥5");
        s.filters.insert("choon".into(), false);
        s.filters.insert("halfwidthAlnum".into(), true);
        assert_eq!(apply_all("コピ一 ＡＢ ￥5", &s), "コピ一 AB ￥5");
    }
}

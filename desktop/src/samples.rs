//! サンプルデータ：目的ごとに並べ、読み込むだけで動きを確かめられる。
//!
//! 中身は exe に埋め込む（どこにコピーしても使える）。足すときは `ALL` に 1 行足すだけ。
//! 「サンプルだけを消す」は `Doc::sample` の印で見分けるので、自分で入れたファイルは残る。

/// 1 つのサンプル。
#[derive(Debug, Clone, Copy)]
pub struct Sample {
    pub id: &'static str,
    /// まとまり（画面ではこの順に見出しを付けて並べる）。
    pub group: &'static str,
    pub title: &'static str,
    pub file: &'static str,
    /// 何を確かめるためのものか。
    pub note: &'static str,
    pub bytes: &'static [u8],
}

macro_rules! sample {
    ($id:literal, $group:literal, $title:literal, $file:literal, $note:literal) => {
        Sample { id: $id, group: $group, title: $title, file: $file, note: $note, bytes: include_bytes!(concat!("../../web/samples/", $file)) }
    };
}

pub const ALL: [Sample; 11] = [
    sample!("invoice", "印字の書類", "請求書（横書き）", "invoice.png", "基本の動き。表の行はタブ区切りでも出せます"),
    sample!("table", "印字の書類", "表（見積書）", "table.png", "同じ行の項目をまとめて読む順を確かめる"),
    sample!("vertical", "印字の書類", "縦書きの文章", "vertical.png", "右の列から左へ読む順になる"),
    sample!("handwriting", "手書き", "手書き風のメモ", "handwriting.png", "手書き風の字体で作った画像。要確認の行が出やすい"),
    sample!("photo", "写真・スキャン", "斜めに撮った写真", "photo.jpg", "傾き・影・ざらつきのある写真"),
    sample!("upside", "写真・スキャン", "上下逆さまのスキャン", "upside-down.png", "ページを正しい向きに直して読む"),
    sample!("skewed", "写真・スキャン", "傾いたスキャン", "skewed.png", "5° 傾いた表。まっすぐにしてから読むので、表の行の順が崩れない"),
    sample!("sideways", "写真・スキャン", "横向きのスキャン", "sideways.png", "90° 回ったページを自動で直す。回転ボタンで読み直しも試せる"),
    sample!("fax", "複数ページ", "FAX（TIFF・2 ページ）", "fax-2pages.tif", "白黒 2 値・FAX 圧縮の複数ページ TIFF"),
    sample!("scanpdf", "複数ページ", "スキャンした PDF（2 ページ）", "scan-2pages.pdf", "文字データの無い PDF は OCR する"),
    sample!("textpdf", "複数ページ", "文字データ入りの PDF", "text-layer.pdf", "OCR せずに PDF の文字を取り出す（速くて正確）"),
];

/// まとまりの名前（出てくる順・重複なし）。
pub fn groups() -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    for s in &ALL {
        if !out.contains(&s.group) {
            out.push(s.group);
        }
    }
    out
}

pub fn find(id: &str) -> Option<&'static Sample> {
    ALL.iter().find(|s| s.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sample_has_content_and_a_unique_id() {
        for s in &ALL {
            assert!(s.bytes.len() > 1000, "{} が空", s.file);
            assert_eq!(ALL.iter().filter(|t| t.id == s.id).count(), 1, "{} が重複", s.id);
        }
        assert_eq!(groups(), vec!["印字の書類", "手書き", "写真・スキャン", "複数ページ"]);
        assert_eq!(find("fax").map(|s| s.file), Some("fax-2pages.tif"));
    }
}

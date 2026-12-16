//! 出力：読み取った文字をまとめて、クリップボード・txt・CSV・JSON・Markdown にする（ブラウザ版の exporters.js と同じ中身）。
//!
//! ここは文字列を作るだけ（ファイルの保存・クリップボードは画面側）。形式を足すときは `ExportFormat` と `render` に足す。

use crate::model::Doc;
use crate::ocr_service::PageView;
use crate::settings::{ExportFormat, Settings};

/// 出力に添える情報。
pub struct Context<'a> {
    pub settings: &'a Settings,
    /// 読み取りに使ったエンジンの名前（JSON に入れる）
    pub engine: &'a str,
    /// 出力した日時（ファイル名・JSON に使う）
    pub now: jiff::Zoned,
}

/// 1 ページの文字を、読む順の文章にする（同じ行の項目は設定の区切りでつなぐ）。
fn page_text(page: &PageView, settings: &Settings) -> String {
    let mut rows: Vec<(u32, Vec<&str>)> = Vec::new();
    for l in &page.lines {
        match rows.iter_mut().find(|(r, _)| *r == l.row) {
            Some((_, items)) => items.push(&l.text),
            None => rows.push((l.row, vec![&l.text])),
        }
    }
    rows.sort_by_key(|(r, _)| *r);
    rows.iter().map(|(_, items)| items.join(settings.join_same_row.separator())).collect::<Vec<_>>().join("\n")
}

/// 1 ファイルの文字。複数ページなら（設定により）「--- 2 ページ ---」で区切る。
pub fn text_of(doc: &Doc, settings: &Settings) -> String {
    let mut out = Vec::new();
    for p in &doc.pages {
        if settings.page_separator && doc.pages.len() > 1 {
            out.push(format!("--- {} ページ ---", p.index + 1));
        }
        out.push(page_text(p, settings));
    }
    out.join("\n")
}

/// 複数ファイルの文字（ファイルごとに「■ 名前」の見出し）。
pub fn combined(docs: &[&Doc], settings: &Settings) -> String {
    if let [doc] = docs {
        return text_of(doc, settings);
    }
    docs.iter().map(|d| format!("■ {}\n{}", d.name, text_of(d, settings))).collect::<Vec<_>>().join("\n\n")
}

/// 保存するときの名前の候補（拡張子なし）。
pub fn base_name(docs: &[&Doc], now: &jiff::Zoned) -> String {
    if let [doc] = docs {
        let stem = doc.name.rsplit_once('.').map_or(doc.name.as_str(), |(s, _)| s);
        return safe_file_name(stem);
    }
    format!("OCR結果_{}件_{}", docs.len(), now.strftime("%Y%m%d_%H%M"))
}

fn safe_file_name(s: &str) -> String {
    let mut out = String::new();
    let mut last_bad = false;
    for c in s.chars() {
        let bad = matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control();
        if !(bad && last_bad) {
            out.push(if bad { '_' } else { c });
        }
        last_bad = bad;
    }
    out
}

/// 形式ごとの中身。
pub fn render(format: ExportFormat, docs: &[&Doc], cx: &Context) -> String {
    match format {
        ExportFormat::Clipboard => combined(docs, cx.settings),
        // Windows のメモ帳などで開きやすいよう、改行は CRLF
        ExportFormat::Txt => combined(docs, cx.settings).replace('\n', "\r\n"),
        ExportFormat::Csv => csv(docs, cx.settings),
        ExportFormat::Json => json(docs, cx),
        ExportFormat::Md => markdown(docs, cx.settings),
    }
}

/// CSV（1 行 = 読み取った 1 行。Excel で文字化けしないよう BOM 付き・CRLF）。
fn csv(docs: &[&Doc], settings: &Settings) -> String {
    let q = |v: String| format!("\"{}\"", v.replace('"', "\"\""));
    let head = ["ファイル", "ページ", "行番号", "段", "文字", "確からしさ(%)", "要確認", "修正済み", "出どころ", "左上x", "左上y", "右下x", "右下y"];
    let mut rows = vec![head.iter().map(|h| q(h.to_string())).collect::<Vec<_>>().join(",")];
    for d in docs {
        for p in &d.pages {
            for (i, l) in p.lines.iter().enumerate() {
                let source = match l.source {
                    crate::ocr_service::Source::Ocr => "OCR",
                    crate::ocr_service::Source::PdfText => "PDFの文字",
                };
                let cells = [
                    d.name.clone(),
                    (p.index + 1).to_string(),
                    (i + 1).to_string(),
                    (l.row + 1).to_string(),
                    l.text.clone(),
                    ((l.score * 100.0).round() as i64).to_string(),
                    if l.needs_review(settings.review_threshold) { "要確認" } else { "" }.to_string(),
                    if l.edited { "修正済み" } else { "" }.to_string(),
                    source.to_string(),
                    (l.rect[0].round() as i64).to_string(),
                    (l.rect[1].round() as i64).to_string(),
                    (l.rect[2].round() as i64).to_string(),
                    (l.rect[3].round() as i64).to_string(),
                ];
                rows.push(cells.into_iter().map(q).collect::<Vec<_>>().join(","));
            }
        }
    }
    format!("\u{FEFF}{}", rows.join("\r\n"))
}

/// JSON（位置・確からしさ付き。ブラウザ版と同じ項目）。
fn json(docs: &[&Doc], cx: &Context) -> String {
    use serde_json::json;
    let documents: Vec<_> = docs
        .iter()
        .map(|d| {
            json!({
                "name": d.name,
                "text": text_of(d, cx.settings),
                "pages": d.pages.iter().map(|p| json!({
                    "page": p.index + 1,
                    "width": p.width,
                    "height": p.height,
                    "source": p.source.code(),
                    // 座標（quad）は、画面に出した画像のもの：元の画像の傾き（skew 度）を直し、さらに時計回りに rotation 度回した画像
                    "rotation": p.rotation,
                    "rotation_origin": p.rotation_origin,
                    "skew": p.skew,
                    "deskew_state": p.deskew_state,
                    "lines": p.lines.iter().map(|l| json!({
                        "text": l.text,
                        "original_text": l.orig,
                        "score": l.score,
                        "row": l.row,
                        "vertical": l.vertical,
                        "edited": l.edited,
                        "quad": l.quad,
                    })).collect::<Vec<_>>(),
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    let data = json!({
        "exported_at": cx.now.timestamp().to_string(),
        "engine": cx.engine,
        "documents": documents,
    });
    serde_json::to_string_pretty(&data).unwrap_or_default()
}

/// Markdown（ファイルが見出し、ページが小見出し。読んだ行はそのまま 1 行ずつ）。
fn markdown(docs: &[&Doc], settings: &Settings) -> String {
    let mut out = Vec::new();
    for d in docs {
        out.push(format!("# {}", d.name));
        for p in &d.pages {
            if d.pages.len() > 1 {
                out.push(format!("## {} ページ", p.index + 1));
            }
            // 行末の空白 2 つは Markdown の改行。行頭の記号が見出しや箇条書きにならないよう \ で逃がす
            let body: Vec<String> = page_text(p, settings).lines().map(|l| format!("{}  ", escape_md(l))).collect();
            out.push(body.join("\n"));
        }
    }
    out.join("\n\n") + "\n"
}

fn escape_md(line: &str) -> String {
    let starts_special = line.starts_with(['#', '>', '-', '+', '*', '|', '`']) || line.split_once(". ").is_some_and(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
    if starts_special { format!("\\{line}") } else { line.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests::{line, page_of};
    use crate::settings::JoinSameRow;

    fn doc(name: &str, pages: Vec<PageView>) -> Doc {
        let mut d = Doc::new(1, name.into(), vec![]);
        d.pages = pages;
        d
    }

    fn table() -> Doc {
        doc("請求書.png", vec![page_of(0, vec![line("品名", 0.99, 0), line("金額", 0.99, 0), line("コピー用紙", 0.5, 1), line("4,800", 0.99, 1)])])
    }

    #[test]
    fn rows_join_with_the_chosen_separator() {
        let mut s = Settings::default();
        assert_eq!(text_of(&table(), &s), "品名 金額\nコピー用紙 4,800");
        s.join_same_row = JoinSameRow::Tab;
        assert_eq!(text_of(&table(), &s), "品名\t金額\nコピー用紙\t4,800");
    }

    #[test]
    fn several_pages_and_files() {
        let s = Settings::default();
        let two = doc("a.pdf", vec![page_of(0, vec![line("一", 1.0, 0)]), page_of(1, vec![line("二", 1.0, 0)])]);
        assert_eq!(text_of(&two, &s), "--- 1 ページ ---\n一\n--- 2 ページ ---\n二");
        let t = table();
        assert!(combined(&[&t, &two], &s).starts_with("■ 請求書.png\n品名 金額"));
    }

    #[test]
    fn csv_marks_review_and_quotes() {
        let t = table();
        let out = csv(&[&t], &Settings::default());
        assert!(out.starts_with('\u{FEFF}'));
        let rows: Vec<&str> = out.split("\r\n").collect();
        assert_eq!(rows.len(), 5);
        assert!(rows[3].contains("\"コピー用紙\",\"50\",\"要確認\""));
        assert!(rows[4].contains("\"4,800\""));
    }

    #[test]
    fn json_keeps_original_text_and_markdown_escapes() {
        let mut t = table();
        t.pages[0].lines[2].text = "コピー用紙 A4".into();
        t.pages[0].lines[2].edited = true;
        let settings = Settings::default();
        let cx = Context { settings: &settings, engine: "PP-OCRv6", now: jiff::Zoned::now() };
        let v: serde_json::Value = serde_json::from_str(&json(&[&t], &cx)).unwrap();
        let l = &v["documents"][0]["pages"][0]["lines"][2];
        assert_eq!((l["text"].as_str(), l["original_text"].as_str(), l["edited"].as_bool()), (Some("コピー用紙 A4"), Some("コピー用紙"), Some(true)));
        let md = markdown(&[&doc("x.png", vec![page_of(0, vec![line("# 見出しではない", 1.0, 0), line("1. 番号", 1.0, 1)])])], &settings);
        assert_eq!(md, "# x.png\n\n\\# 見出しではない  \n\\1. 番号  \n");
    }

    #[test]
    fn file_names_are_safe() {
        let now = jiff::Zoned::now();
        assert_eq!(base_name(&[&doc("a:b?.png", vec![])], &now), "a_b_");
        let (a, b) = (table(), table());
        assert!(base_name(&[&a, &b], &now).starts_with("OCR結果_2件_"));
    }
}

//! 読み取りの履歴：いつ・何を・どの設定で読み取り、どうなったかを後から確かめる。
//!
//! 残すのは要約だけ（日時・ファイル名・件数・設定）。読み取った文字はディスクに残さない
//! （社外秘の書類でも跡が残らないように）。新しい順に最大 `MAX` 件。

use serde::{Deserialize, Serialize};

use crate::model::{DocState, Workspace};
use crate::settings::{self, quality_label};

/// 残す件数の上限。
pub const MAX: usize = 50;
const FILE: &str = "desktop-history.json";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Record {
    /// 始めた・終えた時刻（1970 年からのミリ秒）。
    pub started_ms: i64,
    pub finished_ms: i64,
    pub engine: String,
    /// 速さと精度（「標準」など）。
    pub quality: String,
    pub pdf_dpi: u32,
    pub pdf_text_layer: bool,
    pub done: usize,
    pub failed: usize,
    pub cancelled: usize,
    pub review: usize,
    pub files: Vec<FileRecord>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileRecord {
    pub name: String,
    /// 「完了」「失敗」「中止」など。
    pub status: String,
    pub pages: usize,
    pub lines: usize,
    pub error: Option<String>,
}

impl Record {
    /// 終わったジョブの記録を作る（そのジョブで読んだファイルだけ）。
    pub fn build(w: &Workspace, job: u64, started_ms: i64, finished_ms: i64, engine: &str) -> Self {
        let docs: Vec<_> = w.docs.iter().filter(|d| d.job.is_some_and(|(j, _)| j == job)).collect();
        let count = |s: DocState| docs.iter().filter(|d| d.state == s).count();
        let threshold = w.settings.review_threshold;
        Self {
            started_ms,
            finished_ms,
            engine: engine.to_string(),
            quality: quality_label(w.settings.quality).to_string(),
            pdf_dpi: w.settings.pdf_dpi,
            pdf_text_layer: w.settings.pdf_use_text_layer,
            done: count(DocState::Done),
            failed: count(DocState::Failed),
            // 始まる前に中止したものも中止として数える
            cancelled: docs.iter().filter(|d| matches!(d.state, DocState::Cancelled | DocState::Queued)).count(),
            review: docs.iter().map(|d| d.review_count(threshold)).sum(),
            files: docs
                .iter()
                .map(|d| FileRecord {
                    name: d.name.clone(),
                    status: if d.state == DocState::Queued { DocState::Cancelled } else { d.state }.label().to_string(),
                    pages: d.pages.len(),
                    lines: d.line_count(),
                    error: d.error.clone(),
                })
                .collect(),
        }
    }

    /// 結果の言葉（札に出す）。
    pub fn outcome(&self) -> Outcome {
        if self.failed > 0 {
            Outcome::Failed
        } else if self.cancelled > 0 {
            Outcome::Cancelled
        } else {
            Outcome::Done
        }
    }

    /// 「2026/12/16 14:05」
    pub fn when(&self) -> String {
        jiff::Timestamp::from_millisecond(self.started_ms)
            .map(|t| t.to_zoned(jiff::tz::TimeZone::system()).strftime("%Y/%m/%d %H:%M").to_string())
            .unwrap_or_default()
    }

    /// 「12 秒」「1 分 5 秒」
    pub fn took(&self) -> String {
        let secs = ((self.finished_ms - self.started_ms).max(0) + 500) / 1000;
        if secs < 60 { format!("{secs} 秒") } else { format!("{} 分 {} 秒", secs / 60, secs % 60) }
    }

    /// 「完了 2・失敗 0・中止 0 件／要確認 3 行／12 秒」
    pub fn summary(&self) -> String {
        format!("完了 {}・失敗 {}・中止 {} 件／要確認 {} 行／{}", self.done, self.failed, self.cancelled, self.review, self.took())
    }

    /// 「標準・PDF 200 dpi・PDF の文字を使う」
    pub fn options(&self) -> String {
        let mut s = format!("{}・PDF {} dpi", self.quality, self.pdf_dpi);
        if self.pdf_text_layer {
            s += "・PDF の文字を使う";
        }
        s
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Done,
    Failed,
    Cancelled,
}

/// いまの時刻（ミリ秒）。
pub fn now_ms() -> i64 {
    jiff::Timestamp::now().as_millisecond()
}

/// 新しい記録を先頭に足す（上限を超えた古いものは捨てる）。
pub fn push(log: &mut Vec<Record>, record: Record) {
    log.insert(0, record);
    log.truncate(MAX);
}

/// 前回までの履歴。無い・壊れているときは空（起動を止めない）。
pub fn load() -> Vec<Record> {
    settings::config_file(FILE)
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save(log: &[Record]) -> Result<(), String> {
    settings::save_json(FILE, &log)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(failed: usize, cancelled: usize) -> Record {
        Record {
            started_ms: 0,
            finished_ms: 65_400,
            engine: "e".into(),
            quality: "標準".into(),
            pdf_dpi: 200,
            pdf_text_layer: true,
            done: 1,
            failed,
            cancelled,
            review: 2,
            files: vec![],
        }
    }

    #[test]
    fn words_for_the_card() {
        let r = record(0, 0);
        assert_eq!(r.took(), "1 分 5 秒");
        assert_eq!(r.summary(), "完了 1・失敗 0・中止 0 件／要確認 2 行／1 分 5 秒");
        assert_eq!(r.options(), "標準・PDF 200 dpi・PDF の文字を使う");
        assert_eq!(r.outcome(), Outcome::Done);
        assert_eq!(record(1, 1).outcome(), Outcome::Failed);
        assert_eq!(record(0, 1).outcome(), Outcome::Cancelled);
    }

    #[test]
    fn keeps_the_newest_up_to_max() {
        let mut log = Vec::new();
        for i in 0..(MAX + 3) {
            let mut r = record(0, 0);
            r.started_ms = i as i64;
            push(&mut log, r);
        }
        assert_eq!(log.len(), MAX);
        assert_eq!(log[0].started_ms, (MAX + 2) as i64);
    }
}

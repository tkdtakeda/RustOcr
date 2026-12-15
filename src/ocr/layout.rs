//! 読む順への並べ替え。横書きは上→下・左→右、縦書きは右→左・上→下。

use super::TextLine;
use super::geometry::quad_bounds;

struct Span {
    idx: usize,
    /// 並びの軸（横書きは y、縦書きは x）の範囲
    a0: f32,
    a1: f32,
    /// 行内の軸（横書きは x、縦書きは y）
    b: f32,
}

/// 行を読む順に並べ、`row` に行（段）番号を付ける。
/// `page_flipped` が真なら、ページが 180 度回っているものとして順を決める（座標は元のまま）。
pub fn reading_order(mut lines: Vec<TextLine>, page_flipped: bool) -> Vec<TextLine> {
    if lines.is_empty() {
        return lines;
    }
    let vertical_count = lines.iter().filter(|l| l.vertical).count();
    let vertical_page = vertical_count * 2 > lines.len();

    let mut spans: Vec<Span> = lines
        .iter()
        .enumerate()
        .map(|(idx, l)| {
            let (mut x0, mut y0, mut x1, mut y1) = quad_bounds(&l.quad);
            if page_flipped {
                (x0, x1, y0, y1) = (-x1, -x0, -y1, -y0);
            }
            if vertical_page {
                // 右の段から読むため、x を反転して扱う
                Span { idx, a0: -x1, a1: -x0, b: y0 }
            } else {
                Span { idx, a0: y0, a1: y1, b: x0 }
            }
        })
        .collect();
    spans.sort_by(|p, q| ((p.a0 + p.a1) / 2.0).total_cmp(&((q.a0 + q.a1) / 2.0)));

    // 並びの軸で半分以上重なるものを同じ行にまとめる
    let mut rows: Vec<Vec<Span>> = Vec::new();
    for s in spans {
        let joined = rows.last_mut().is_some_and(|row| {
            let (r0, r1) = row.iter().fold((f32::MAX, f32::MIN), |(a, b), x| (a.min(x.a0), b.max(x.a1)));
            let overlap = s.a1.min(r1) - s.a0.max(r0);
            let base = (s.a1 - s.a0).min(r1 - r0).max(1.0);
            overlap / base > 0.5
        });
        if joined {
            rows.last_mut().unwrap().push(s);
        } else {
            rows.push(vec![s]);
        }
    }

    let mut order: Vec<(usize, u32)> = Vec::with_capacity(lines.len());
    for (r, mut row) in rows.into_iter().enumerate() {
        row.sort_by(|p, q| p.b.total_cmp(&q.b));
        order.extend(row.into_iter().map(|s| (s.idx, r as u32)));
    }
    let mut slots: Vec<Option<TextLine>> = lines.drain(..).map(Some).collect();
    order
        .into_iter()
        .map(|(i, r)| {
            let mut l = slots[i].take().expect("each line is placed once");
            l.row = r;
            l
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, x0: f32, y0: f32, x1: f32, y1: f32, vertical: bool) -> TextLine {
        TextLine {
            text: text.into(),
            score: 1.0,
            quad: [[x0, y0], [x1, y0], [x1, y1], [x0, y1]],
            vertical,
            source: "ocr",
            row: 0,
        }
    }

    #[test]
    fn horizontal_rows_then_left_to_right() {
        let out = reading_order(vec![
            line("C", 0.0, 50.0, 40.0, 70.0, false),
            line("B", 60.0, 2.0, 100.0, 22.0, false),
            line("A", 0.0, 0.0, 40.0, 20.0, false),
        ], false);
        let t: Vec<_> = out.iter().map(|l| (l.text.as_str(), l.row)).collect();
        assert_eq!(t, vec![("A", 0), ("B", 0), ("C", 1)]);
    }

    #[test]
    fn vertical_columns_right_to_left() {
        let out = reading_order(vec![
            line("左", 0.0, 0.0, 20.0, 100.0, true),
            line("右", 50.0, 0.0, 70.0, 100.0, true),
        ], false);
        assert_eq!(out[0].text, "右");
    }

    #[test]
    fn flipped_page_reads_from_bottom_right() {
        let out = reading_order(vec![
            line("後", 0.0, 0.0, 40.0, 20.0, false),
            line("先", 0.0, 50.0, 40.0, 70.0, false),
        ], true);
        assert_eq!(out[0].text, "先");
    }
}

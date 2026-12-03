//! 是正前後写真レイアウト（本体の「カードレイアウト変更 → 是正前後写真レイアウトの作成」と同じ形）。
//!
//! 寸法と各値は、本体が作ったカードを「テンプレートとして登録」して書き出した TPL から決めた
//! （`tests/fixtures/corrective/`、`docs/MECHANICS.md` の「是正前後写真レイアウト」）。

use crate::doc::TableRow;
use crate::layout::a4_division;
#[cfg(test)]
use crate::tpl::KIND_PICTURE;
use crate::tpl::{Body, CaptionBody, Header, Object, PictureBody, SjisString, Template};

/// 本体の初期値と同じ項目
pub const DEFAULT_FIELDS: [&str; 2] = ["(自由入力1)", "(自由入力2)"];

/// カードの左・上・右の余白、写真と行の間（インチ）
const MARGIN: f64 = 0.1;
/// 是正前と是正後の列の間
const COLUMN_GAP: f64 = 0.2;
/// 行の下の余白（写真の高さが行で決まるとき、カードの下端との間）
const BOTTOM: f64 = 0.2;
const ROW_HEIGHT: f64 = 0.3;
/// 写真の縦横比（高さ / 幅）
const PHOTO_ASPECT: f64 = 0.75;
/// 項目名の列は、いちばん長い項目名の cp932 のバイト数 × 6pt に、これを足した幅
const LABEL_PAD: f64 = 0.1;
const FONT_SIZE_PT: u16 = 12;
/// 本体で確かめていない小さなカードのための下限・上限（このアプリの決め事）
const MIN_PHOTO_HEIGHT: f64 = 0.3;
const LABEL_MAX_RATIO: f64 = 0.5;

/// 「新規テンプレート」で決める、是正前後写真レイアウトの中身
#[derive(Clone, Debug, PartialEq)]
pub struct CorrectiveSpec {
    pub before: Vec<TableRow>,
    pub after: Vec<TableRow>,
    /// 是正後も是正前と同じ項目にする（本体の「是正後表示項目も同じ設定にする」）
    pub same_after: bool,
    /// 写真の下に確保する行数（本体の「表示項目として N 行分の領域を写真の下に確保する」）
    pub rows: usize,
}

impl Default for CorrectiveSpec {
    fn default() -> Self {
        let rows: Vec<TableRow> = DEFAULT_FIELDS.iter().map(|f| TableRow::new(*f)).collect();
        Self {
            rows: rows.len(),
            before: rows.clone(),
            after: rows,
            same_after: true,
        }
    }
}

impl CorrectiveSpec {
    pub fn before_fields(&self) -> Vec<String> {
        self.before.iter().map(|r| r.field.clone()).collect()
    }

    pub fn after_fields(&self) -> Vec<String> {
        let rows = if self.same_after {
            &self.before
        } else {
            &self.after
        };
        rows.iter().map(|r| r.field.clone()).collect()
    }

    /// 確保する行数は、項目の数より少なくできない
    pub fn min_rows(&self) -> usize {
        self.before
            .len()
            .max(if self.same_after { 0 } else { self.after.len() })
    }

    pub fn reserved_rows(&self) -> usize {
        self.rows.max(self.min_rows())
    }

    pub fn template(&self, header: Header) -> Template {
        corrective_template(
            header,
            &self.before_fields(),
            &self.after_fields(),
            self.reserved_rows(),
        )
    }
}

/// 写真枠を 2 つ（是正前・是正後）横に並べ、それぞれの下に項目名＋項目値の行を置いたテンプレート。
/// `rows` は写真の下に確保する行数（項目の数より多ければ、余りは空けておく）
pub fn corrective_template(
    header: Header,
    before: &[String],
    after: &[String],
    rows: usize,
) -> Template {
    let (w, h) = a4_division(&header);
    let rows = rows.max(before.len()).max(after.len());
    let col_w = (w - 2.0 * MARGIN - COLUMN_GAP) / 2.0;
    let room = h - 2.0 * MARGIN - BOTTOM - rows as f64 * ROW_HEIGHT;
    let photo_h = (col_w * PHOTO_ASPECT).min(room).max(MIN_PHOTO_HEIGHT);
    let photo_w = photo_h / PHOTO_ASPECT;
    let mut objects = Vec::new();
    for (side, fields) in [before, after].into_iter().enumerate() {
        let x = MARGIN + side as f64 * (col_w + COLUMN_GAP);
        let left = x + (col_w - photo_w) / 2.0;
        let mut picture = Object::new(
            Body::Picture(PictureBody {
                cc: side as u32,
                ec: Some(side as u32 + 1),
                ..PictureBody::default()
            }),
            [left, MARGIN, left + photo_w, MARGIN + photo_h],
        );
        // 本体は、是正前後の写真枠だけを 'OBJ2'（+0xec 付き）で書く
        picture.tag_version = 2;
        objects.push(picture);
        let label_w = label_width(fields).min(col_w * LABEL_MAX_RATIO);
        let top = MARGIN + photo_h + MARGIN;
        for (k, f) in fields.iter().enumerate() {
            let y = top + k as f64 * ROW_HEIGHT;
            for (is_value, x0, x1) in [(false, x, x + label_w), (true, x + label_w, x + col_w)] {
                let text = if is_value { "" } else { f.as_str() };
                let mut body = CaptionBody::new(text, f, is_value, FONT_SIZE_PT);
                body.t108 = side as i32;
                let mut o = Object::new(Body::Caption(body), [x0, y, x1, y + ROW_HEIGHT]);
                o.link = side as u32 + 1;
                objects.push(o);
            }
        }
    }
    Template {
        header,
        objects,
        ..Default::default()
    }
}

fn label_width(fields: &[String]) -> f64 {
    let bytes = fields
        .iter()
        .map(|f| SjisString::from_str(f).0.len())
        .max()
        .unwrap_or(0);
    bytes as f64 * f64::from(FONT_SIZE_PT) / 2.0 / 72.0 + LABEL_PAD
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields(fs: &[&str]) -> Vec<String> {
        fs.iter().map(|f| f.to_string()).collect()
    }

    /// 本体が作ったカードを「テンプレートとして登録」した TPL と、同じ設定で作ったものを比べる
    #[test]
    fn matches_the_layouts_the_real_app_made() {
        let cases: [(&[u8], &[&str], usize); 3] = [
            (
                include_bytes!("../tests/fixtures/corrective/1x3_2rows.TPL"),
                &DEFAULT_FIELDS,
                2,
            ),
            (
                include_bytes!("../tests/fixtures/corrective/1x3_4rows_reserved.TPL"),
                &DEFAULT_FIELDS,
                4,
            ),
            (
                include_bytes!("../tests/fixtures/corrective/1x2_3items.TPL"),
                &["(自由入力1)", "(自由入力2)", "写真ファイル日本語名"],
                3,
            ),
        ];
        for (bytes, fs, rows) in cases {
            let real = Template::parse(bytes).unwrap();
            let ours = corrective_template(real.header.clone(), &fields(fs), &fields(fs), rows);
            let ours = Template::parse(&ours.to_bytes()).unwrap();
            assert_eq!(ours.header, real.header, "{fs:?} {rows}");
            assert_eq!(ours.objects.len(), real.objects.len());
            for (i, (a, b)) in ours.objects.iter().zip(&real.objects).enumerate() {
                for k in 0..4 {
                    assert!(
                        (a.rect[k] - b.rect[k]).abs() < 1e-9,
                        "{rows} 行 #{i}: {:?} / 本体 {:?}",
                        a.rect,
                        b.rect
                    );
                }
                let mut a = a.clone();
                a.rect = b.rect;
                assert_eq!(&a, b, "{rows} 行 #{i}");
            }
        }
    }

    #[test]
    fn after_side_has_its_own_fields_and_belongs_to_the_second_photo() {
        let t = corrective_template(
            Header::default(),
            &fields(&["写真タイトル"]),
            &fields(&["撮影箇所", "撮影年月日"]),
            0,
        );
        let summary: Vec<_> = t
            .objects
            .iter()
            .map(|o| match &o.body {
                Body::Picture(p) => (o.link, format!("写真 {} {:?}", p.cc, p.ec), o.tag_version),
                Body::Caption(c) => (
                    o.link,
                    format!("{} {} {}", c.field.to_string_lossy(), c.is_value, c.t108),
                    o.tag_version,
                ),
                _ => unreachable!(),
            })
            .collect();
        assert_eq!(
            summary,
            [
                (0, "写真 0 Some(1)".into(), 2),
                (1, "写真タイトル 0 0".into(), 2),
                (1, "写真タイトル 1 0".into(), 2),
                (0, "写真 1 Some(2)".into(), 2),
                (2, "撮影箇所 0 1".into(), 2),
                (2, "撮影箇所 1 1".into(), 2),
                (2, "撮影年月日 0 1".into(), 2),
                (2, "撮影年月日 1 1".into(), 2),
            ]
        );
        // 行は多いほうの 2 行ぶん確保し、両方の写真の大きさがそろう
        let pictures: Vec<_> = t
            .objects
            .iter()
            .filter(|o| o.kind == KIND_PICTURE)
            .collect();
        let size = |o: &Object| (o.rect[2] - o.rect[0], o.rect[3] - o.rect[1]);
        let (a, b) = (size(pictures[0]), size(pictures[1]));
        assert!((a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9);
        let (w, h) = a4_division(&Header::default());
        let room = h - 2.0 * MARGIN - BOTTOM - 2.0 * ROW_HEIGHT;
        assert!((size(pictures[0]).1 - room.min((w - 0.4) / 2.0 * PHOTO_ASPECT)).abs() < 1e-9);
    }

    #[test]
    fn small_cards_keep_a_photo_and_a_value_column() {
        // 3×5 の小さなカードに、長い項目名を 6 行。本体で確かめていない大きさなので、このアプリの下限・上限で守る
        let header = Header {
            cols: 3,
            rows: 5,
            ..Header::default()
        };
        let fs = fields(&["写真ファイル日本語名"; 6]);
        let t = corrective_template(header.clone(), &fs, &fs, 6);
        let (w, _) = a4_division(&header);
        let col_w = (w - 2.0 * MARGIN - COLUMN_GAP) / 2.0;
        for o in &t.objects {
            let width = o.rect[2] - o.rect[0];
            match &o.body {
                Body::Picture(_) => {
                    assert!((o.rect[3] - o.rect[1] - MIN_PHOTO_HEIGHT).abs() < 1e-9)
                }
                Body::Caption(c) if c.is_value == 0 => {
                    assert!((width - col_w * LABEL_MAX_RATIO).abs() < 1e-9)
                }
                _ => assert!(width > 0.0),
            }
        }
    }

    #[test]
    fn spec_rows_follow_the_items() {
        let mut s = CorrectiveSpec::default();
        assert_eq!(s.before_fields(), fields(&DEFAULT_FIELDS));
        assert_eq!((s.min_rows(), s.reserved_rows()), (2, 2));
        s.rows = 5;
        assert_eq!(s.reserved_rows(), 5, "項目より多く確保できる");
        s.same_after = false;
        s.after = vec![TableRow::new("工種"); 3];
        assert_eq!(s.after_fields(), fields(&["工種"; 3]));
        s.rows = 1;
        assert_eq!(s.reserved_rows(), 3, "項目の数より少なくはできない");
        s.same_after = true;
        assert_eq!(
            s.after_fields(),
            s.before_fields(),
            "同じ設定なら是正前の項目"
        );
        assert_eq!(s.reserved_rows(), 2);
        let t = s.template(Header::default());
        assert_eq!(t.objects.len(), 2 + 2 * 2 * 2);
    }
}

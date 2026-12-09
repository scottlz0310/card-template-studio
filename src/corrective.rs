//! 是正前後写真レイアウト（本体の「カードレイアウト変更 → 是正前後写真レイアウトの作成」と同じ形）。
//!
//! 寸法と各値は、本体が作ったカードを「テンプレートとして登録」して書き出した TPL から決めた
//! （`tests/fixtures/corrective/`、`docs/MECHANICS.md` の「是正前後写真レイアウト」）。

use crate::doc::TableRow;
use crate::layout::{a4_division, layout_label};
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
/// 本体で確かめていない小さなカードのための下限・上限（このアプリの決め事）。
/// 写真の高さがこれより小さくなる組み合わせは作らない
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

    pub fn template(&self, header: Header) -> Result<Template, String> {
        corrective_template(
            header,
            &self.before_fields(),
            &self.after_fields(),
            self.reserved_rows(),
        )
    }
}

/// このカードに、写真の高さ `MIN_PHOTO_HEIGHT` 以上を保って確保できる行数。
/// カードの幅が足りず、行が無くても写真が収まらないときは `None`
pub fn max_rows(header: &Header) -> Option<usize> {
    let (w, h) = a4_division(header);
    if column_width(w) * PHOTO_ASPECT < MIN_PHOTO_HEIGHT {
        return None;
    }
    let free = h - 2.0 * MARGIN - BOTTOM - MIN_PHOTO_HEIGHT;
    // 浮動小数の誤差で、ちょうど収まる行数を落とさないよう少し足す
    Some(((free + 1e-9) / ROW_HEIGHT).floor().max(0.0) as usize)
}

fn column_width(card_w: f64) -> f64 {
    (card_w - 2.0 * MARGIN - COLUMN_GAP) / 2.0
}

/// 写真枠を 2 つ（是正前・是正後）横に並べ、それぞれの下に項目名＋項目値の行を置いたテンプレート。
/// `rows` は写真の下に確保する行数（項目の数より多ければ、余りは空けておく）。
/// 写真と行がカードに収まらないときは、理由を返して作らない
pub fn corrective_template(
    header: Header,
    before: &[String],
    after: &[String],
    rows: usize,
) -> Result<Template, String> {
    let rows = rows.max(before.len()).max(after.len());
    let card = layout_label(header.cols, header.rows, header.is_portrait());
    match max_rows(&header) {
        None => {
            return Err(format!(
                "{card}のカードは幅が狭く、是正前・是正後の写真を並べられません。横の分割数を減らしてください。"
            ));
        }
        Some(max) if rows > max => {
            return Err(format!(
                "{card}のカードに確保できるのは {max} 行までです（いまは {rows} 行）。項目か行数を減らすか、縦の分割数を減らしてください。"
            ));
        }
        Some(_) => {}
    }
    let (w, h) = a4_division(&header);
    let col_w = column_width(w);
    let room = h - 2.0 * MARGIN - BOTTOM - rows as f64 * ROW_HEIGHT;
    let photo_h = (col_w * PHOTO_ASPECT).min(room);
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
                body.sync_t108_for_field(crate::doc::is_construction_field(f));
                let mut o = Object::new(Body::Caption(body), [x0, y, x1, y + ROW_HEIGHT]);
                o.link = side as u32 + 1;
                objects.push(o);
            }
        }
    }
    Ok(Template {
        header,
        objects,
        ..Default::default()
    })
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
            let ours =
                corrective_template(real.header.clone(), &fields(fs), &fields(fs), rows).unwrap();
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
        )
        .unwrap();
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

    /// 選べるすべての分割数・向きで、確保できる最大の行数なら写真と行がカードの中に収まり、
    /// 1 行でも多ければ作らない。幅の足りないカードは作らない
    #[test]
    fn every_layout_fits_up_to_max_rows_and_refuses_beyond() {
        let fs = fields(&["写真ファイル日本語名"]);
        let mut checked = 0;
        for cols in 1..=crate::layout_picker::CUSTOM_MAX {
            for rows in 1..=crate::layout_picker::CUSTOM_MAX {
                for orientation in [0, 1] {
                    let header = Header {
                        cols,
                        rows,
                        orientation,
                        ..Header::default()
                    };
                    let Some(max) = max_rows(&header) else {
                        assert!(corrective_template(header, &fs, &fs, 0).is_err());
                        continue;
                    };
                    let (w, h) = a4_division(&header);
                    if max == 0 {
                        assert!(corrective_template(header, &fs, &fs, 1).is_err());
                        continue;
                    }
                    let t = corrective_template(header.clone(), &fs, &fs, max).unwrap();
                    let col_w = column_width(w);
                    for o in &t.objects {
                        let [l, top, r, b] = o.rect;
                        assert!(
                            l >= 0.0 && top >= 0.0 && r <= w + 1e-9 && b <= h + 1e-9,
                            "{cols}x{rows} {orientation}: {:?}",
                            o.rect
                        );
                        if let Body::Picture(_) = o.body {
                            assert!(b - top >= MIN_PHOTO_HEIGHT - 1e-9);
                            assert!(r - l <= col_w + 1e-9);
                        }
                    }
                    let err = corrective_template(header, &fs, &fs, max + 1).unwrap_err();
                    assert!(err.contains(&format!("{max} 行まで")), "{err}");
                    checked += 1;
                }
            }
        }
        assert!(checked > 100, "{checked}");
    }

    /// レビューで見つかった組み合わせ: 横 4×縦 5 の横向きに「標準 6 行」は収まらない
    #[test]
    fn landscape_4x5_refuses_six_rows() {
        let header = Header {
            cols: 4,
            rows: 5,
            orientation: 0,
            ..Header::default()
        };
        let max = max_rows(&header).unwrap();
        assert!(max < 6, "{max}");
        let fs = fields(&[
            "工種",
            "種別",
            "細別",
            "写真タイトル",
            "撮影箇所",
            "撮影年月日",
        ]);
        let err = corrective_template(header, &fs, &fs, 6).unwrap_err();
        assert!(err.contains("横4×縦5（横向き）"), "{err}");
    }

    #[test]
    fn long_labels_keep_a_value_column() {
        let fs = fields(&["写真ファイル日本語名"; 1]);
        let header = Header {
            cols: 3,
            rows: 4,
            ..Header::default()
        };
        let t = corrective_template(header.clone(), &fs, &fs, 1).unwrap();
        let col_w = column_width(a4_division(&header).0);
        let label = t
            .objects
            .iter()
            .find(|o| matches!(&o.body, Body::Caption(c) if c.is_value == 0))
            .unwrap();
        assert!((label.rect[2] - label.rect[0] - col_w * LABEL_MAX_RATIO).abs() < 1e-9);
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
        let t = s.template(Header::default()).unwrap();
        assert_eq!(t.objects.len(), 2 + 2 * 2 * 2);
    }

    #[test]
    fn corrective_template_sets_t108_minus_one_for_construction_fields() {
        let before = fields(&["工事名称", "工種"]);
        let after = fields(&["受注者名", "種別"]);
        let t = corrective_template(Header::default(), &before, &after, 2).unwrap();
        let captions: Vec<_> = t
            .objects
            .iter()
            .filter_map(|o| match &o.body {
                Body::Caption(c) => Some((c.field.to_string_lossy(), c.t108)),
                _ => None,
            })
            .collect();
        assert_eq!(
            captions,
            vec![
                ("工事名称".into(), -1),
                ("工事名称".into(), -1),
                ("工種".into(), 0),
                ("工種".into(), 0),
                ("受注者名".into(), -1),
                ("受注者名".into(), -1),
                ("種別".into(), 1),
                ("種別".into(), 1),
            ]
        );
    }
}

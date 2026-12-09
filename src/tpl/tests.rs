use super::error::ParseError;
use super::io::{Reader, Writer};
use super::*;

fn sample() -> Template {
    let mut t = Template::default();
    t.objects.push(Object::new(
        Body::Picture(PictureBody::default()),
        [0.1, 0.25, 4.63, 3.65],
    ));
    t.objects.push(Object::new(
        Body::Caption(CaptionBody::new("写真タイトル", "写真タイトル", false, 12)),
        [4.73, 0.25, 5.67, 0.45],
    ));
    t.objects.push(Object::new(
        Body::Caption(CaptionBody::new("", "写真タイトル", true, 12)),
        [5.67, 0.25, 8.17, 0.45],
    ));
    t
}

/// 図形（種類 7）の本体: 共通 45 バイト + u32 ×5 + double ×2
fn rect_shape_bytes(shape: u32) -> Vec<u8> {
    let mut w = Writer::default();
    for v in [0u32, 0] {
        w.u32(v);
    }
    w.u8(0);
    for v in [1u32, 6, 1, 1, 0x0000ff, 1, 0, 0x00ffcc, 0] {
        w.u32(v);
    }
    for v in [shape, 0, 1, 8, 8] {
        w.u32(v);
    }
    w.f64(0.3);
    w.f64(0.3);
    w.out
}

#[test]
fn roundtrip_built_template() {
    let t = sample();
    let bytes = t.to_bytes();
    let back = Template::parse(&bytes).expect("parse");
    assert_eq!(back.objects, t.objects);
    assert_eq!(back.to_bytes(), bytes);
}

#[test]
fn passthrough_shapes_roundtrip_unchanged() {
    for shape in 0..5u32 {
        let mut t = sample();
        t.header.sub_version = 4;
        t.objects.push(Object {
            tag_version: 3,
            kind: KIND_RECT,
            link: 0,
            rect: [1.0, 1.0, 2.0, 2.0],
            body: Body::Passthrough(rect_shape_bytes(shape)),
            trailer: Some(7),
        });
        let bytes = t.to_bytes();
        let back = Template::parse(&bytes).expect("parse");
        assert_eq!(back.to_bytes(), bytes, "shape {shape}");
        let view = back.objects[3].shape_view().expect("view");
        assert_eq!(view.shape, ShapeKind::from_u32(shape));
        assert_eq!(view.base.pen_color, 0x0000ff);
        assert_eq!(back.objects[3].trailer, Some(7));
    }
}

#[test]
fn sub_version_follows_object_versions() {
    let cases: [(u8, u32, u16, u16); 4] = [
        (2, KIND_CAPTION, 2, 2),
        (1, KIND_CAPTION, 1, 1),
        (2, KIND_PICTURE, 2, 3),
        (3, KIND_RECT, 2, 4),
    ];
    for (tag_version, kind, sub, expected) in cases {
        let mut t = Template::default();
        t.header.sub_version = sub;
        let body = match kind {
            KIND_CAPTION => Body::Caption(CaptionBody::new("a", "", false, 12)),
            KIND_PICTURE => Body::Picture(PictureBody::default()),
            _ => Body::Passthrough(rect_shape_bytes(0)),
        };
        t.objects.push(Object {
            tag_version,
            kind,
            link: 0,
            rect: [0.0, 0.0, 1.0, 1.0],
            body,
            trailer: None,
        });
        assert_eq!(
            t.required_sub_version(),
            expected,
            "{kind} OBJ{tag_version}"
        );
    }
}

#[test]
fn folder_names() {
    let cases = [
        ("TEMP1x3_V", Some((1, 3, 1))),
        ("TEMP2x1_H", Some((2, 1, 0))),
        ("TEMPx_V", None),
        ("Other", None),
    ];
    for (name, expected) in cases {
        assert_eq!(parse_folder_name(name), expected, "{name}");
    }
    let h = Header {
        cols: 2,
        rows: 2,
        orientation: 0,
        ..Default::default()
    };
    assert_eq!(h.folder_name(), "TEMP2x2_H");
}

#[test]
fn rejects_bad_files() {
    let cases: [&[u8]; 3] = [b"", b"XXXX", b"TMP1\x01\x00\x09\x00"];
    for data in cases {
        assert!(Template::parse(data).is_err());
    }
}

/// 実物のテンプレートで「読んで書いたら同じバイト列」になるか。
/// CARD_TPL_SAMPLES に TMPEXP フォルダを指定したときだけ動く。
#[test]
fn roundtrip_real_samples() {
    let Ok(dir) = std::env::var("CARD_TPL_SAMPLES") else {
        return;
    };
    let mut n = 0;
    for sub in std::fs::read_dir(&dir).unwrap().flatten() {
        if !sub.path().is_dir() {
            continue;
        }
        for f in std::fs::read_dir(sub.path()).unwrap().flatten() {
            let p = f.path();
            if p.extension().map(|e| e.eq_ignore_ascii_case("tpl")) != Some(true) {
                continue;
            }
            let data = std::fs::read(&p).unwrap();
            let t = Template::parse(&data).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
            assert_eq!(t.to_bytes(), data, "{}", p.display());
            n += 1;
        }
    }
    assert!(n > 0, "サンプルが見つかりません");
    eprintln!("{n} 個のテンプレートが一致");
}

// ----- 補助 -----

fn passthrough(kind: u32, body: Vec<u8>, tag_version: u8) -> Object {
    Object {
        tag_version,
        kind,
        link: 0,
        rect: [0.0, 0.0, 1.0, 1.0],
        body: Body::Passthrough(body),
        trailer: (tag_version >= 3).then_some(0),
    }
}

fn base_bytes(w: &mut Writer) {
    w.u32(0);
    w.u32(0);
    w.u8(0);
    for v in [1u32, 6, 1, 1, 0x0000ff, 1, 0, 0x00ffcc, 0] {
        w.u32(v);
    }
}

fn pattern_bytes() -> Vec<u8> {
    let mut b = rect_shape_bytes(2);
    b.extend_from_slice(&7u32.to_le_bytes());
    b
}

fn poly_bytes(points: &[(f64, f64)]) -> Vec<u8> {
    let mut w = Writer::default();
    base_bytes(&mut w);
    w.u32(points.len() as u32);
    for &(x, y) in points {
        w.f64(x);
        w.f64(y);
    }
    w.out
}

fn draw_object_bytes() -> Vec<u8> {
    (0..22).collect()
}

/// 参考図。意味の分からない値も保持して書き戻すことを確かめるため、既定値と違う値を入れる
fn draft(tag_version: u8) -> Object {
    let mut o = Object::new(
        Body::Draft(DraftBody {
            head: [1; 32],
            u0: 2,
            u1: 3,
            s0: SjisString::from_str("参考図"),
            s1: SjisString::from_str("a"),
            u2: 4,
            u3: 5,
            image_w: 2000,
            image_h: 800,
            s2: SjisString::from_str("1"),
            index: 6,
            s3: SjisString::from_str("b"),
            u5: 7,
        }),
        [0.0, 0.0, 1.0, 1.0],
    );
    o.tag_version = tag_version;
    o
}

/// 実機（2026-12-04）で、写真に結び付けた 2000×800 の参考図をカードの左上に置き、
/// テンプレートとして登録した TPL の参考図の部分（見出し 44 バイト + 本体 69 バイト）
const REAL_DRAFT_OBJECT: &str = "4f424a31 06000000 00000000     0000000000000000 0000000000000000 f67abd5eafd71340 f0f7fbfd7ebfff3f     0000000000000000000000000000000000000000000000000000000000000000     00000000 00000000 00 00 00000000 00000000 d0070000 20030000 0130 00000000 00 03000000";

fn cm_value(tag_version: u8) -> Object {
    let mut o = Object::new(
        Body::CmValue(CmValueBody {
            text: SjisString::from_str("施工管理値"),
            c0: 1,
            count: 2,
            design_color: 3,
            actual_color: 4,
            border_color: 5,
            face: string_to_fixed("ＭＳ ゴシック"),
            fmt: default_format(9),
            layout: 6,
            name_style: 7,
            has_border: 8,
            border_weight: 9,
            x144: 10,
            ext: (tag_version > 1).then(|| (11, 12, vec![[5u8; 68], [6u8; 68]])),
        }),
        [0.0, 0.0, 2.0, 1.0],
    );
    o.tag_version = tag_version;
    o
}

fn everything() -> Template {
    let mut t = sample();
    t.header.sub_version = 4;
    t.card_color = 0x00c0_ffee;
    t.objects.push(cm_value(1));
    t.objects.push(cm_value(2));
    t.objects
        .push(passthrough(KIND_DRAW_OBJECT, draw_object_bytes(), 1));
    t.objects.push(draft(2));
    t.objects.push(Object::new(
        Body::Shape(ShapeBody::new(ShapeKind::RoundRect)),
        [0.0, 0.0, 1.0, 1.0],
    ));
    t.objects.push(Object::new(
        Body::Shape(ShapeBody::new(ShapeKind::Cloud)),
        [0.0, 0.0, 1.0, 1.0],
    ));
    t.objects.push(Object::new(
        Body::Poly(PolyBody {
            base: DrawBase {
                raw_98: 1,
                ..DrawBase::default()
            },
            points: vec![(0.0, 0.0), (1.0, 0.5), (0.5, 1.0)],
        }),
        [0.0, 0.0, 1.0, 1.0],
    ));
    t
}

// ----- 往復・種別 -----

#[test]
fn roundtrip_every_object_kind() {
    let t = everything();
    let bytes = t.to_bytes();
    let back = Template::parse(&bytes).expect("parse");
    assert_eq!(back.to_bytes(), bytes);
    assert_eq!(back.objects, t.objects);
    assert_eq!(back.card_color, 0x00c0_ffee);
    assert_eq!(back.header.sub_version, 4);
}

#[test]
fn old_tag_versions_drop_the_newer_fields() {
    // 版 1 の文字項目は枠線の色・太さを持たず、写真枠は +0xec を持たない
    let mut c = CaptionBody::new("a", "", false, 12);
    c.border_style = None;
    let mut t = Template::default();
    let mut o = Object::new(Body::Caption(c), [0.0, 0.0, 1.0, 1.0]);
    o.tag_version = 1;
    t.objects.push(o);
    t.objects.push(Object::new(
        Body::Picture(PictureBody::default()),
        [0.0, 1.0, 1.0, 2.0],
    ));
    let back = Template::parse(&t.to_bytes()).unwrap();
    assert_eq!(back.objects, t.objects);
    match &back.objects[0].body {
        Body::Caption(c) => assert!(c.border_style.is_none()),
        _ => unreachable!(),
    }
    match &back.objects[1].body {
        Body::Picture(p) => assert!(p.ec.is_none()),
        _ => unreachable!(),
    }
}

#[test]
fn picture_with_newer_tag_keeps_extra_field() {
    let p = PictureBody {
        ec: Some(0x1234),
        ..PictureBody::default()
    };
    let mut o = Object::new(Body::Picture(p), [0.0, 0.0, 1.0, 1.0]);
    o.tag_version = 2;
    let mut t = Template::default();
    t.objects.push(o);
    let back = Template::parse(&t.to_bytes()).unwrap();
    match &back.objects[0].body {
        Body::Picture(p) => assert_eq!(p.ec, Some(0x1234)),
        _ => unreachable!(),
    }
}

#[test]
fn reversed_rect_is_kept_but_normalized_on_demand() {
    let o = Object::new(
        Body::Caption(CaptionBody::new("a", "", false, 12)),
        [3.0, 4.0, 1.0, 2.0],
    );
    assert_eq!(o.rect, [3.0, 4.0, 1.0, 2.0]);
    assert_eq!(o.normalized(), [1.0, 2.0, 3.0, 4.0]);
    let mut t = Template::default();
    t.objects.push(o);
    let back = Template::parse(&t.to_bytes()).unwrap();
    assert_eq!(back.objects[0].rect, [3.0, 4.0, 1.0, 2.0]);
}

#[test]
fn long_strings_use_extended_length() {
    let cases = [0usize, 1, 254, 255, 256, 1000];
    for n in cases {
        let s = SjisString(vec![b'a'; n]);
        let mut w = Writer::default();
        w.cstring(&s);
        let mut r = Reader::new(&w.out);
        assert_eq!(r.cstring().unwrap(), s, "{n}");
        assert_eq!(r.pos, w.out.len(), "{n}");
    }
    let mut w = Writer::default();
    w.cstring(&SjisString(vec![b'a'; 255]));
    assert_eq!(&w.out[..3], &[0xff, 0xff, 0x00]);
}

#[test]
fn four_byte_string_length_is_rejected() {
    let mut r = Reader::new(&[0xff, 0xff, 0xff, 0, 0]);
    assert!(r.cstring().is_err());
}

// ----- 異常系 -----

#[test]
fn every_truncation_is_an_error_not_a_panic() {
    let bytes = everything().to_bytes();
    for n in 0..bytes.len() {
        assert!(Template::parse(&bytes[..n]).is_err(), "{n} バイトで成功");
    }
    assert!(Template::parse(&bytes).is_ok());
}

#[test]
fn rejects_structural_damage() {
    let good = sample().to_bytes();
    let with = |f: &dyn Fn(&mut Vec<u8>)| {
        let mut b = good.clone();
        f(&mut b);
        Template::parse(&b).unwrap_err().to_string()
    };
    // ヘッダ（TMP1 の直後は version u16, sub_version u16）
    assert!(with(&|b| b[4] = 2).contains("対応していない版"));
    assert!(with(&|b| b[6] = 5).contains("対応していない版"));
    assert!(with(&|b| b[0] = b'X').contains("TMP1"));
    // 並び: TMP1(0) 版(4) 副版(6) 入力区分(8) 向き(12) 横(16) 縦(18) CARD(20) 背景色(24) 個数(28) 最初の OBJ(32)
    assert!(with(&|b| b[20] = b'X').contains("CARD"));
    // オブジェクト数が大きすぎる
    assert!(with(&|b| b[28..32].copy_from_slice(&20_000u32.to_le_bytes())).contains("大きすぎ"));
    // OBJ タグ
    assert!(with(&|b| b[32] = b'X').contains("OBJ ヘッダ"));
    assert!(with(&|b| b[35] = b'9').contains("OBJ ヘッダ"));
    // 未知の種類
    assert!(with(&|b| b[36..40].copy_from_slice(&42u32.to_le_bytes())).contains("未知の種類 42"));
    // 末尾の余り
    assert!(with(&|b| b.push(0)).contains("未知のデータ"));
}

#[test]
fn errors_name_the_object_and_offset() {
    let mut b = sample().to_bytes();
    b.truncate(b.len() - 3);
    let e = Template::parse(&b).unwrap_err();
    assert!(e.message.contains("3 個目のオブジェクト"), "{e}");
    assert!(e.to_string().contains("バイト目"), "{e}");
}

#[test]
fn oversized_counts_are_rejected() {
    // 施工管理値の行数
    let mut t = Template::default();
    t.objects.push(cm_value(2));
    let mut bytes = t.to_bytes();
    let at = bytes.len() - 2 * 68 - 4;
    bytes[at..at + 4].copy_from_slice(&20_000u32.to_le_bytes());
    assert!(
        Template::parse(&bytes)
            .unwrap_err()
            .message
            .contains("行数")
    );
    // 多角形の点の数
    let mut t = Template::default();
    let mut poly = poly_bytes(&[]);
    let n = poly.len() - 4;
    poly[n..].copy_from_slice(&200_000u32.to_le_bytes());
    t.objects.push(passthrough(KIND_POLY, poly, 3));
    assert!(
        Template::parse(&t.to_bytes())
            .unwrap_err()
            .message
            .contains("点の数")
    );
}

// ----- オブジェクトの性質 -----

#[test]
fn object_versions_and_labels() {
    // (オブジェクト, 版, 表示名)
    let mut value = Object::new(
        Body::Caption(CaptionBody::new("", "工種", true, 12)),
        [0.0; 4],
    );
    let cases: Vec<(Object, u32, &str)> = vec![
        (
            Object::new(Body::Picture(PictureBody::default()), [0.0; 4]),
            10,
            "写真枠",
        ),
        (
            Object::new(
                Body::Caption(CaptionBody::new("a", "", false, 12)),
                [0.0; 4],
            ),
            10,
            "文字",
        ),
        (value.clone(), 10, "項目値"),
        (cm_value(1), 10, "施工管理値"),
        (cm_value(2), 11, "施工管理値"),
        (
            passthrough(KIND_DRAW_OBJECT, draw_object_bytes(), 1),
            10,
            "部品",
        ),
        (draft(1), 10, "参考図"),
        (draft(2), 11, "参考図"),
        (
            Object::new(Body::Shape(ShapeBody::new(ShapeKind::Rectangle)), [0.0; 4]),
            12,
            "四角形",
        ),
        (
            Object::new(Body::Shape(ShapeBody::new(ShapeKind::RoundRect)), [0.0; 4]),
            12,
            "角丸四角形",
        ),
        (
            Object::new(Body::Shape(ShapeBody::new(ShapeKind::Ellipse)), [0.0; 4]),
            12,
            "楕円",
        ),
        (
            Object::new(Body::Shape(ShapeBody::new(ShapeKind::Line)), [0.0; 4]),
            12,
            "直線",
        ),
        (
            Object::new(Body::Shape(ShapeBody::new(ShapeKind::Arrow)), [0.0; 4]),
            12,
            "矢印",
        ),
        (
            Object::new(Body::Shape(ShapeBody::new(ShapeKind::Cloud)), [0.0; 4]),
            12,
            "雲マーク",
        ),
        (
            Object::new(
                Body::Poly(PolyBody::triangle_in([0.0, 0.0, 1.0, 1.0])),
                [0.0, 0.0, 1.0, 1.0],
            ),
            12,
            "多角形",
        ),
        (
            Object::new(
                Body::Picture(PictureBody::new_pattern(PatternKind::Arrow1, 0, 0xff)),
                [0.0, 0.0, 1.0, 1.0],
            ),
            10,
            "パターン",
        ),
    ];
    for (o, version, label) in &cases {
        assert_eq!(o.object_version(), *version, "{label}");
        assert_eq!(o.kind_label(), *label);
    }
    value.tag_version = 3;
    assert_eq!(value.object_version(), 12);
}

/// 項目値（データの枠）は is_value = 1 だけ。0（項目名）と -1（項目に結び付かない固定文字）は
/// 表示文字を描く側で、-1 は読んだまま保持して書き戻す（#22）。
#[test]
fn is_value_cell_only_for_one_and_minus_one_roundtrips() {
    let cases = [
        (1, true, "項目値"),
        (0, false, "文字"),
        (-1, false, "文字"),
        (2, false, "文字"),
    ];
    for (is_value, expect_cell, label) in cases {
        let mut c = CaptionBody::new("撮影日", "", false, 12);
        c.is_value = is_value;
        c.t108 = is_value.min(0);
        let o = Object::new(Body::Caption(c), [0.0, 0.0, 1.0, 1.0]);
        let Body::Caption(c) = &o.body else {
            unreachable!()
        };
        assert_eq!(c.is_value_cell(), expect_cell, "is_value = {is_value}");
        assert_eq!(o.kind_label(), label, "is_value = {is_value}");

        let mut t = Template::default();
        t.objects.push(o);
        let back = Template::parse(&t.to_bytes()).unwrap();
        let Body::Caption(b) = &back.objects[0].body else {
            unreachable!()
        };
        assert_eq!(
            (b.is_value, b.t108),
            (is_value, is_value.min(0)),
            "往復で保持"
        );
    }
}

#[test]
fn shape_view_reads_geometry_of_shapes_and_polys() {
    let mut rect_tpl = Template::default();
    rect_tpl
        .objects
        .push(passthrough(KIND_RECT, rect_shape_bytes(1), 3));
    let rect = Template::parse(&rect_tpl.to_bytes())
        .unwrap()
        .objects
        .remove(0);
    let v = rect.shape_view().unwrap();
    assert_eq!(v.shape, ShapeKind::RoundRect);
    assert_eq!(v.round, (0.3, 0.3));
    assert_eq!(v.base.brush_color, 0x00ffcc);
    assert!(v.points.is_empty());

    let mut pat_tpl = Template::default();
    pat_tpl
        .objects
        .push(passthrough(KIND_PATTERN, pattern_bytes(), 3));
    let pattern = Template::parse(&pat_tpl.to_bytes())
        .unwrap()
        .objects
        .remove(0);
    assert_eq!(pattern.shape_view().unwrap().shape, ShapeKind::Cloud);

    let pts = [(0.0, 0.0), (1.0, 0.5), (0.5, 1.0)];
    let mut poly_tpl = Template::default();
    poly_tpl
        .objects
        .push(passthrough(KIND_POLY, poly_bytes(&pts), 3));
    let poly = Template::parse(&poly_tpl.to_bytes())
        .unwrap()
        .objects
        .remove(0);
    let v = poly.shape_view().unwrap();
    assert_eq!(v.shape, ShapeKind::Polygon);
    assert_eq!(v.points, pts);

    // 図形でないものは None
    assert!(
        passthrough(KIND_DRAW_OBJECT, draw_object_bytes(), 1)
            .shape_view()
            .is_none()
    );
    assert!(sample().objects[0].shape_view().is_none());
}

#[test]
fn shape_kinds() {
    let cases = [
        (0, ShapeKind::Rectangle, "四角形"),
        (1, ShapeKind::RoundRect, "角丸四角形"),
        (2, ShapeKind::Ellipse, "楕円"),
        (3, ShapeKind::Line, "直線"),
        (4, ShapeKind::Arrow, "矢印"),
        (99, ShapeKind::Rectangle, "四角形"),
    ];
    for (v, kind, label) in cases {
        assert_eq!(ShapeKind::from_u32(v), kind);
        assert_eq!(kind.label(), label);
    }
    assert_eq!(ShapeKind::Polygon.label(), "多角形");
}

#[test]
fn real_draft_object_reads_and_writes_back_unchanged() {
    let hex: String = REAL_DRAFT_OBJECT
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .collect();
    let bytes: Vec<u8> = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect();
    assert_eq!(bytes.len(), 44 + 69);
    let mut r = Reader::new(&bytes);
    let o = codec::read_object(&mut r).expect("参考図を読める");
    assert_eq!(r.pos, bytes.len());
    assert_eq!(o.kind, KIND_DRAFT);
    assert_eq!(o.tag_version, 1);
    assert_eq!(o.link, 0);
    let Body::Draft(d) = &o.body else {
        panic!("参考図として読む");
    };
    assert_eq!((d.image_w, d.image_h), (2000, 800));
    // 画像の大きさ以外は、新しく置く参考図の既定値と同じ
    let defaults = DraftBody {
        image_w: 2000,
        image_h: 800,
        ..DraftBody::default()
    };
    assert_eq!(d, &defaults);
    assert!(!o.is_passthrough());
    assert_eq!(o.kind_label(), "参考図");

    let mut w = Writer::default();
    codec::write_object(&mut w, &o);
    assert_eq!(w.out, bytes);
    // 新しく置く参考図も同じ見出しの版（OBJ1）
    assert_eq!(
        Object::new(Body::Draft(DraftBody::default()), [0.0; 4]).tag_version,
        1
    );
}

#[test]
fn passthrough_and_editable_flags() {
    let o = passthrough(KIND_RECT, rect_shape_bytes(0), 3);
    assert!(o.is_passthrough());
    assert!(!sample().objects[0].is_passthrough());
}

#[test]
#[should_panic(expected = "透過保持")]
fn passthrough_objects_cannot_be_created_from_scratch() {
    let _ = Object::new(Body::Passthrough(vec![]), [0.0; 4]);
}

#[test]
fn required_sub_version_never_goes_down() {
    let picture = |tag| {
        let mut o = Object::new(Body::Picture(PictureBody::default()), [0.0; 4]);
        o.tag_version = tag;
        o
    };
    let caption = Object::new(
        Body::Caption(CaptionBody::new("a", "", false, 12)),
        [0.0; 4],
    );
    let rect = passthrough(KIND_RECT, rect_shape_bytes(0), 3);
    // (ヘッダの値, オブジェクト, 期待)
    let cases = [
        (4u16, picture(2), 4u16),
        (1, picture(2), 3),
        (1, rect.clone(), 4),
        (3, rect, 4),
        (3, caption, 3),
    ];
    for (sub, o, expected) in cases {
        let mut t = Template::default();
        t.header.sub_version = sub;
        t.objects.push(o);
        assert_eq!(t.required_sub_version(), expected, "{sub}");
    }
    assert_eq!(Template::default().required_sub_version(), 2);
}

#[test]
fn to_bytes_writes_required_sub_version() {
    let mut t = Template::default();
    t.header.sub_version = 2;
    t.objects
        .push(passthrough(KIND_RECT, rect_shape_bytes(0), 3));
    let bytes = t.to_bytes();
    assert_eq!(u16::from_le_bytes([bytes[6], bytes[7]]), 4);
    assert_eq!(t.header.sub_version, 2, "元のヘッダは書き換えない");
}

// ----- 文字列・色・書式 -----

#[test]
fn sjis_strings() {
    let cases = [
        "",
        "abc",
        "写真タイトル",
        "ＭＳ Ｐゴシック",
        "撮影年月日 2026/11/09",
    ];
    for s in cases {
        let sj = SjisString::from_str(s);
        assert_eq!(sj.to_string_lossy(), s);
        assert_eq!(sj.is_empty(), s.is_empty());
        assert!(!sjis_unmappable(s));
    }
    assert!(sjis_unmappable("😀"));
    assert!(!sjis_unmappable("①"));
}

#[test]
fn fixed_strings_are_nul_terminated_and_truncated() {
    let f: [u8; 8] = string_to_fixed("ＭＳ ゴシック");
    assert_eq!(f[7], 0, "終端を必ず残す");
    assert_eq!(fixed_to_string(&f), "ＭＳ ゴ", "7 バイトに収まる分");
    let f: [u8; 32] = string_to_fixed("ＭＳ Ｐゴシック");
    assert_eq!(fixed_to_string(&f), "ＭＳ Ｐゴシック");
    assert_eq!(fixed_to_string(b"abc"), "abc");
    assert_eq!(fixed_to_string(b"ab\0cd"), "ab");
    assert_eq!(fixed_to_string(&[]), "");
}

#[test]
fn colorref_roundtrip() {
    let cases = [
        (0x0000_0000u32, [0u8, 0, 0]),
        (0x00ff_ffff, [255, 255, 255]),
        (0x0000_00ff, [255, 0, 0]),
        (0x00ff_0000, [0, 0, 255]),
        (0x0080_4020, [0x20, 0x40, 0x80]),
    ];
    for (c, rgb) in cases {
        assert_eq!(colorref_rgb(c), rgb, "{c:#x}");
        assert_eq!(rgb_colorref(rgb), c & 0x00ff_ffff, "{c:#x}");
    }
    assert_eq!(
        colorref_rgb(0xff12_3456),
        [0x56, 0x34, 0x12],
        "上位バイトは無視"
    );
}

#[test]
fn default_format_has_documented_values() {
    let f = default_format(14);
    assert_eq!(read_fmt_u16(&f, fmt_off::SIZE), 14);
    assert_eq!(read_fmt(&f, fmt_off::WEIGHT), 400);
    assert_eq!(f[fmt_off::HORIZONTAL], 1);
    assert_eq!(f[fmt_off::WRAP], 1);
    assert_eq!(f[fmt_off::ITALIC], 0);
    assert_eq!(read_fmt(&f, fmt_off::BG_COLOR), 0x00ff_ffff);
    assert_eq!(f.len(), FMT_LEN);
}

#[test]
fn fmt_accessors_roundtrip_and_stay_in_their_bytes() {
    let mut raw = default_format(12);
    let before = raw;
    {
        let mut f = Fmt(&mut raw);
        f.set_flag(fmt_off::ITALIC, true);
        f.set_u8(fmt_off::ALIGN, 2);
        f.set_u16(fmt_off::LINE_SPACE, 130);
        f.set_u32(fmt_off::TEXT_COLOR, 0x0012_3456);
        assert!(f.flag(fmt_off::ITALIC));
        assert_eq!(f.u8(fmt_off::ALIGN), 2);
        assert_eq!(f.u16(fmt_off::LINE_SPACE), 130);
        assert_eq!(f.u32(fmt_off::TEXT_COLOR), 0x0012_3456);
        f.set_flag(fmt_off::ITALIC, false);
    }
    let touched: Vec<usize> = (0..FMT_LEN).filter(|&k| raw[k] != before[k]).collect();
    let allowed: Vec<usize> = [0x06, 0x0e, 0x0f, 0x1c, 0x1d, 0x1e, 0x1f].into();
    for k in touched {
        assert!(allowed.contains(&k), "想定外のバイト {k:#x}");
    }
}

// ----- ヘッダ -----

#[test]
fn header_orientation_and_folder_names() {
    let cases = [
        (1u32, 1u16, 3u16, true, "TEMP1x3_V"),
        (0, 2, 2, false, "TEMP2x2_H"),
        (7, 4, 5, true, "TEMP4x5_V"),
    ];
    for (orientation, cols, rows, portrait, folder) in cases {
        let h = Header {
            orientation,
            cols,
            rows,
            ..Header::default()
        };
        assert_eq!(h.is_portrait(), portrait);
        assert_eq!(h.folder_name(), folder);
        let (c, r, o) = parse_folder_name(folder).unwrap();
        assert_eq!((c, r, o != 0), (cols, rows, portrait));
    }
}

#[test]
fn folder_name_parser_rejects_malformed_names() {
    for name in [
        "",
        "TEMP",
        "TEMP1x3",
        "TEMP1x3_X",
        "TEMPaxb_V",
        "TEMP1_3_V",
        "temp1x3_V",
    ] {
        assert_eq!(parse_folder_name(name), None, "{name:?}");
    }
    assert_eq!(parse_folder_name("TEMP10x20_v"), Some((10, 20, 1)));
    assert_eq!(parse_folder_name("TEMP1x1_h"), Some((1, 1, 0)));
}

#[test]
fn a4_constants() {
    assert!((A4_SHORT_INCH * MM_PER_INCH - 210.0).abs() < 1e-9);
    assert!((A4_LONG_INCH * MM_PER_INCH - 297.0).abs() < 1e-9);
    assert_eq!(EXPINF_TEXT, b"Ver7.10Template\r\n");
}

#[test]
fn parse_error_display_includes_offset() {
    let e = ParseError {
        offset: 12,
        message: "壊れています".into(),
    };
    assert_eq!(e.to_string(), "12 バイト目: 壊れています");
}

#[test]
fn border_width_table() {
    assert_eq!(BORDER_WIDTHS_MM, [0.1, 0.3, 0.7]);
}

/// 写真枠の frame_style: 下位 4 ビット = 形、bit 4〜7 = 枠線の太さ。範囲外は四角・枠線なし（#25）
#[test]
fn picture_frame_style_decodes_shape_and_border() {
    use PictureBorder::{Medium, None as NoBorder, Thick, Thin};
    use PictureShape::{Ellipse, Rect, Rounded};
    let cases = [
        (0x00, Rect, NoBorder),
        (0x11, Rounded, Thin),
        (0x01, Rounded, NoBorder),
        (0x02, Ellipse, NoBorder),
        (0x03, Ellipse, NoBorder),
        (0x04, Rect, NoBorder),
        (0x0f, Rect, NoBorder),
        (0x10, Rect, Thin),
        (0x21, Rounded, Medium),
        (0x31, Rounded, Thick),
        (0x41, Rounded, NoBorder),
        (0xf1, Rounded, NoBorder),
        (0x111, Rounded, Thin),
        (0x811, Rounded, Thin),
    ];
    for (bits, shape, border) in cases {
        let p = PictureBody {
            frame_style: bits,
            ..PictureBody::default()
        };
        assert_eq!(p.shape(), shape, "frame_style = {bits:#x}");
        assert_eq!(p.border(), border, "frame_style = {bits:#x}");
    }
}

#[test]
fn picture_frame_setters_keep_the_other_bits() {
    // 上位ビット（0x100）と、範囲外の形・太さを持つ値は、触っていない側をそのまま保つ
    let base = 0x100 | 0x20 | 0x03;
    let mut p = PictureBody {
        frame_style: base,
        ..PictureBody::default()
    };
    p.set_shape(PictureShape::Rounded);
    assert_eq!(p.frame_style, 0x100 | 0x20 | 0x01, "太さと上位ビットは保つ");
    p.set_border(PictureBorder::Thick);
    assert_eq!(p.frame_style, 0x100 | 0x30 | 0x01, "形と上位ビットは保つ");
    p.set_border(PictureBorder::None);
    p.set_shape(PictureShape::Ellipse);
    assert_eq!(p.frame_style, 0x100 | 0x02);

    for shape in PictureShape::ALL {
        for border in PictureBorder::ALL {
            let mut p = PictureBody::default();
            p.set_shape(shape);
            p.set_border(border);
            assert_eq!((p.shape(), p.border()), (shape, border));
        }
    }
}

#[test]
fn picture_frame_style_roundtrips_unchanged() {
    for bits in [0x00, 0x11, 0x31, 0x03, 0xf4, 0x811] {
        let mut t = Template::default();
        let body = PictureBody {
            frame_style: bits,
            border_color: 0x4080ff,
            ..PictureBody::default()
        };
        t.objects
            .push(Object::new(Body::Picture(body), [0.0, 0.0, 1.0, 1.0]));
        let back = Template::parse(&t.to_bytes()).unwrap();
        let Body::Picture(b) = &back.objects[0].body else {
            unreachable!()
        };
        assert_eq!((b.frame_style, b.border_color), (bits, 0x4080ff));
    }
}

/// 新規の写真枠・文字項目の既定値は、本体（現場編集長 CALSMASTER Ver.25）が
/// 「通常レイアウトの作成」で作った TPL の値と同じ（実機の生成物から。#18）。
/// フォント名も同じ（メイリオ）。
#[test]
fn new_part_defaults_match_the_real_app() {
    let p = PictureBody::default();
    assert_eq!(
        (p.frame_style, p.border_color, p.cc, p.d0, p.d4, p.d8),
        (0, 0, 0, 0, 0, 0),
        "四角・枠線なし"
    );
    assert_eq!((p.e0, p.e8, p.ec), (0xffff_ffff, 3, None));
    assert_eq!(p.crop, [0; 32]);

    let real_fmt: [u8; FMT_LEN] = [
        0x00, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x0c, 0x00, 0x07, 0x00, 0x03, 0x00, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x90, 0x01, 0x00, 0x00, 0xd3, 0xff, 0xff, 0xff, 0x00, 0x00,
        0x00, 0x00, 0x80, 0x80, 0x80, 0x00, 0x80, 0x80, 0x80, 0x00, 0xff, 0xff, 0xff, 0x00,
    ];
    for is_value in [false, true] {
        let c = CaptionBody::new("写真タイトル", "写真タイトル", is_value, 12);
        assert_eq!(c.fmt, real_fmt, "書式 44 バイト（is_value = {is_value}）");
        assert_eq!(
            (c.is_value, c.t108, c.border, c.border_inset, c.border_style),
            (is_value as i32, 0, 1, 0, Some((0, 0)))
        );
        assert_eq!(c.value.to_string_lossy(), "0");
        assert_eq!(fixed_to_string(&c.face), "メイリオ");
        assert_eq!(fixed_to_string(&c.face), DEFAULT_FACE);
    }
}

#[test]
fn cm_value_layout_conversion_and_roundtrip_preserve_other_fields() {
    let cases = [
        (
            0u32,
            Some(CmValueLayout::PerItem),
            "項目ごとに表示",
            "項目ごと",
        ),
        (1, Some(CmValueLayout::Horizontal), "横に並べる", "横"),
        (2, Some(CmValueLayout::Vertical), "縦に並べる", "縦"),
    ];
    for (code, expected, label, short) in cases {
        let kind = CmValueLayout::from_code(code);
        assert_eq!(kind, expected);
        let kind = kind.unwrap();
        assert_eq!(kind.code(), code);
        assert_eq!(kind.label(), label);
        assert_eq!(kind.short_label(), short);
    }
    for unknown in [3u32, 99, u32::MAX] {
        assert_eq!(CmValueLayout::from_code(unknown), None);
    }

    let mut obj = cm_value(2);
    let orig = match &obj.body {
        Body::CmValue(c) => c.clone(),
        _ => unreachable!(),
    };
    if let Body::CmValue(c) = &mut obj.body {
        c.set_layout_kind(CmValueLayout::Vertical);
    }
    let mut t = Template::default();
    t.objects.push(obj);
    let back = Template::parse(&t.to_bytes()).unwrap();
    let Body::CmValue(after) = &back.objects[0].body else {
        unreachable!()
    };
    assert_eq!(after.layout, 2);
    assert_eq!(after.layout_kind(), Some(CmValueLayout::Vertical));
    // 表示形式以外はすべて保持される（c0・x144・差の入力行を含む）
    let mut expected = orig;
    expected.layout = 2;
    assert_eq!(*after, expected);
}

#[test]
fn pattern_object_roundtrips_and_matches_real_app_bits() {
    // 実機 E2E_112_shapes2.TPL のパターン 2 件と同じビット配置
    let arw = PictureBody::new_pattern(PatternKind::Arrow1, 0, 0x0000_00ff);
    assert!(arw.is_pattern());
    assert_eq!(arw.frame_style, 0x0000_0100);
    assert_eq!(arw.path.to_string_lossy(), "arw1_1.bmp");
    assert_eq!((arw.cc, arw.d4, arw.d8), (0xffff_ffff, 256, 256));

    let mut maru = PictureBody::new_pattern(PatternKind::Circle, 1, 0x0000_00ff);
    assert_eq!(maru.frame_style, 0x0041_0100);
    assert_eq!(maru.path.to_string_lossy(), "maru_2.bmp");
    // 既存の c4 ディレクトリを保ってファイル名だけ差し替える
    maru.c4 = SjisString::from_str("D:\\Custom\\PATTERN\\maru_2.bmp");
    maru.set_pattern(PatternKind::Arrow3, 15);
    assert_eq!(maru.frame_style, 0x002f_0100);
    assert_eq!(maru.path.to_string_lossy(), "arw3_16.bmp");
    assert_eq!(
        maru.c4.to_string_lossy(),
        "D:\\Custom\\PATTERN\\arw3_16.bmp"
    );

    // bit 8 が立っていても path が空なら通常の写真枠（過去実験 0x111 との整合）
    let photo_with_bit8 = PictureBody {
        frame_style: 0x0111,
        ..PictureBody::default()
    };
    assert!(!photo_with_bit8.is_pattern());

    let mut t = Template::default();
    t.objects
        .push(Object::new(Body::Picture(arw), [0.0, 0.0, 2.0, 2.0]));
    t.objects
        .push(Object::new(Body::Picture(maru), [2.0, 0.0, 4.0, 2.0]));
    let bytes = t.to_bytes();
    let back = Template::parse(&bytes).unwrap();
    assert_eq!(back, t);
    assert_eq!(back.to_bytes(), bytes);
}

#[test]
fn shape_and_poly_roundtrip_and_poly_follows_rect_transforms() {
    let mut t = Template::default();
    for &kind in ShapeKind::EDITABLE_SHAPES {
        let mut s = ShapeBody::new(kind);
        s.base.pen_width = 4;
        s.base.pen_width_y = 4;
        s.base.brush = 1;
        t.objects
            .push(Object::new(Body::Shape(s), [0.5, 0.5, 1.5, 1.5]));
    }
    let mut poly = Object::new(
        Body::Poly(PolyBody::triangle_in([1.0, 1.0, 3.0, 3.0])),
        [1.0, 1.0, 3.0, 3.0],
    );
    poly.translate(1.0, 0.5);
    assert_eq!(poly.rect, [2.0, 1.5, 4.0, 3.5]);
    let Body::Poly(pb) = &poly.body else {
        unreachable!()
    };
    assert_eq!(pb.points, vec![(3.0, 1.5), (4.0, 3.5), (2.0, 3.5)]);

    poly.set_rect([2.0, 1.5, 6.0, 5.5]);
    let Body::Poly(pb2) = &poly.body else {
        unreachable!()
    };
    assert_eq!(pb2.points, vec![(4.0, 1.5), (6.0, 5.5), (2.0, 5.5)]);

    // 反転した rect（l > r, t > b）を持つ多角形へ正規化済み矩形を渡しても頂点が鏡像反転しない
    let mut rev_poly = Object::new(
        Body::Poly(PolyBody {
            base: DrawBase {
                raw_98: 1,
                ..DrawBase::default()
            },
            points: vec![(1.0, 1.0), (3.0, 1.5), (1.5, 3.0)],
        }),
        [3.0, 3.0, 1.0, 1.0],
    );
    rev_poly.set_rect([1.0, 1.0, 3.0, 3.0]);
    let Body::Poly(rpb) = &rev_poly.body else {
        unreachable!()
    };
    assert_eq!(rpb.points, vec![(1.0, 1.0), (3.0, 1.5), (1.5, 3.0)]);

    t.objects.push(poly);
    let bytes = t.to_bytes();
    let back = Template::parse(&bytes).unwrap();
    assert_eq!(back.header.sub_version, 4);
    assert_eq!(back.objects, t.objects);
    assert_eq!(back.to_bytes(), bytes);
}

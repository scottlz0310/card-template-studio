use super::*;

use super::draw::*;
use super::geometry::*;
use super::snap::*;
use super::tool::*;
use super::view::*;
use crate::doc::Document;
use crate::layout::card_frame;
use crate::test_support::Harness;
use crate::tpl::{self, Body, MM_PER_INCH, Object, fmt_off};
use crate::tpl::{KIND_PICTURE, Template};
use egui::Modifiers;
use egui::{Color32, FontFamily, Pos2, Rect, pos2, vec2};

#[test]
fn snapping_picks_nearest_target() {
    let cases = [
        (vec![1.0, 2.0], vec![1.05, 3.0], 0.1, (0.05, Some(1.05))),
        (vec![1.0], vec![2.0], 0.1, (0.0, None)),
        (vec![0.0, 5.0], vec![4.98, 0.09], 0.1, (-0.02, Some(4.98))),
    ];
    for (edges, targets, tol, (d, g)) in cases {
        let (bd, bg) = best_snap(&edges, &targets, tol);
        assert!((bd - d).abs() < 1e-9, "{edges:?}");
        assert_eq!(bg, g);
    }
}

#[test]
fn font_family_from_face_name() {
    let cases = [
        ("メイリオ", "meiryo"),
        ("Meiryo UI", "meiryo"),
        ("游ゴシック", "gothic"),
        ("游明朝", "mincho"),
        ("ＭＳ Ｐゴシック", "pgothic"),
        ("ＭＳ ゴシック", "gothic"),
        ("ＭＳ Ｐ明朝", "pmincho"),
        ("ＭＳ 明朝", "mincho"),
        ("Arial", "pgothic"),
    ];
    for (face, key) in cases {
        assert_eq!(font_family(face), FontFamily::Name(key.into()), "{face}");
    }
}

// ----- 純粋な計算 -----

#[test]
fn rect_helpers() {
    assert_eq!(norm([2.0, 3.0, 1.0, 0.5]), [1.0, 0.5, 2.0, 3.0]);
    assert_eq!(norm([0.0, 0.0, 1.0, 1.0]), [0.0, 0.0, 1.0, 1.0]);
    let b = bounds_of([[1.0, 1.0, 2.0, 2.0], [0.5, 1.5, 3.0, 1.8]].into_iter());
    assert_eq!(b, [0.5, 1.0, 3.0, 2.0]);
}

#[test]
fn snap_to_grid() {
    let cases = [
        (1.04, 0.1, 1.0),
        (1.06, 0.1, 1.1),
        (1.234, 0.0, 1.234),
        (1.234, -1.0, 1.234),
    ];
    for (v, grid, expected) in cases {
        assert!((snap(v, grid) - expected).abs() < 1e-9, "{v} {grid}");
    }
    assert_eq!(snap_point((1.04, 2.06), 0.1, false), (1.04, 2.06));
    let (x, y) = snap_point((1.04, 2.06), 0.1, true);
    assert!((x - 1.0).abs() < 1e-9 && (y - 2.1).abs() < 1e-9);
}

#[test]
fn snap_candidates_include_card_and_neighbors() {
    let t = Template {
        objects: vec![cap([1.0, 1.0, 2.0, 1.5]), cap([3.0, 2.0, 4.0, 3.0])],
        ..Template::default()
    };
    let doc = Document::new(t, "t", None);
    let frame = card_frame(&doc.template);
    let (xs, ys) = candidates(&doc, &frame, &[0], true);
    assert!(xs.contains(&0.0) && xs.contains(&frame.width));
    assert!(xs.contains(&3.0) && xs.contains(&3.5) && xs.contains(&4.0));
    assert!(!xs.contains(&1.5), "動かす物自身は吸着先にしない");
    assert!(ys.contains(&2.0) && ys.contains(&3.0));
    let (xs, _) = candidates(&doc, &frame, &[], false);
    assert!(!xs.contains(&3.0), "物への吸着を切ると物の端は出ない");
    let used = frame.used.expect("1x3 は実測あり");
    assert!(xs.contains(&used[0]) && xs.contains(&used[2]));
}

#[test]
fn default_sizes_follow_tool() {
    let cases = [
        (Tool::Picture, 80.0, 60.0),
        (Tool::Row, 70.0, 5.0),
        (Tool::Label, 25.0, 5.0),
        (Tool::Value, 25.0, 5.0),
    ];
    for (tool, w, h) in cases {
        let (dw, dh) = default_size(tool, &TableSpec::default());
        assert!((dw * MM_PER_INCH - w).abs() < 1e-9, "{tool:?}");
        assert!((dh * MM_PER_INCH - h).abs() < 1e-9, "{tool:?}");
    }
}

#[test]
fn tool_labels_and_hints_are_distinct() {
    let all = [
        Tool::Select,
        Tool::Picture,
        Tool::Label,
        Tool::Value,
        Tool::Row,
    ];
    let labels: std::collections::BTreeSet<_> = all.iter().map(|t| t.label()).collect();
    let hints: std::collections::BTreeSet<_> = all.iter().map(|t| t.hint()).collect();
    assert_eq!(labels.len(), all.len());
    assert_eq!(hints.len(), all.len());
}

#[test]
fn handles_cover_all_edges() {
    let r = Rect::from_min_max(pos2(10.0, 20.0), pos2(30.0, 60.0));
    let cases = [
        (Handle::NW, pos2(10.0, 20.0), (true, true, false, false)),
        (Handle::N, pos2(20.0, 20.0), (false, true, false, false)),
        (Handle::NE, pos2(30.0, 20.0), (false, true, true, false)),
        (Handle::E, pos2(30.0, 40.0), (false, false, true, false)),
        (Handle::SE, pos2(30.0, 60.0), (false, false, true, true)),
        (Handle::S, pos2(20.0, 60.0), (false, false, false, true)),
        (Handle::SW, pos2(10.0, 60.0), (true, false, false, true)),
        (Handle::W, pos2(10.0, 40.0), (true, false, false, false)),
    ];
    assert_eq!(Handle::ALL.len(), cases.len());
    for (h, pos, moves) in cases {
        assert_eq!(h.pos(r), pos, "{h:?}");
        assert_eq!(h.moves(), moves, "{h:?}");
        let _ = h.cursor();
    }
}

#[test]
fn transform_roundtrips_between_inch_and_screen() {
    let xf = Xf {
        origin: pos2(100.0, 50.0),
        ppi: 200.0,
    };
    assert_eq!(xf.pt(1.0, 0.5), pos2(300.0, 150.0));
    assert_eq!(xf.inch(pos2(300.0, 150.0)), (1.0, 0.5));
    let r = xf.rect([1.0, 0.5, 0.0, 0.0]);
    assert_eq!(r.min, pos2(100.0, 50.0));
    assert_eq!(r.max, pos2(300.0, 150.0));
}

#[test]
fn colorref_converts_to_color32() {
    assert_eq!(color(0x00ff_0000), Color32::from_rgb(0, 0, 255));
    assert_eq!(color(0x0000_00ff), Color32::from_rgb(255, 0, 0));
}

#[test]
fn sample_values_cover_known_fields() {
    for f in crate::doc::KNOWN_FIELDS {
        let s = sample_value(f);
        assert!(!s.is_empty(), "{f}");
    }
    for f in crate::doc::CONSTRUCTION_FIELDS {
        let s = sample_value(f);
        assert!(!s.is_empty(), "{f}");
    }
    assert_eq!(sample_value("未知の項目"), "（データ）");
    assert_eq!(sample_value("写真タイトル"), "床掘状況");
    assert_eq!(sample_value("工事名称"), "国道○号舗装修繕工事");
}

#[test]
fn place_creates_objects_per_tool() {
    let cases = [
        (Tool::Picture, 1usize, KIND_PICTURE),
        (Tool::Label, 1, tpl::KIND_CAPTION),
        (Tool::Value, 1, tpl::KIND_CAPTION),
        (Tool::Row, 2, tpl::KIND_CAPTION),
        (Tool::CmValue, 1, tpl::KIND_CM_VALUE),
        (Tool::Draft, 1, tpl::KIND_DRAFT),
        (Tool::Shape, 1, tpl::KIND_RECT),
        (Tool::Pattern, 1, KIND_PICTURE),
        (Tool::Select, 0, 0),
    ];
    for (tool, count, kind) in cases {
        let mut doc = Document::new(Template::default(), "t", None);
        place(
            &mut doc,
            tool,
            (1.0, 1.0),
            (3.0, 2.0),
            &TableSpec::default(),
        );
        assert_eq!(doc.template.objects.len(), count, "{tool:?}");
        if let Some(o) = doc.template.objects.first() {
            assert_eq!(o.kind, kind, "{tool:?}");
            if tool != Tool::Row {
                assert_eq!(o.rect, [1.0, 1.0, 3.0, 2.0], "{tool:?}");
            }
        }
    }
}

#[test]
fn place_uses_default_size_for_tiny_drags() {
    let mut doc = Document::new(Template::default(), "t", None);
    place(
        &mut doc,
        Tool::Picture,
        (1.0, 1.0),
        (1.0, 1.0),
        &TableSpec::default(),
    );
    let (dw, dh) = default_size(Tool::Picture, &TableSpec::default());
    let r = doc.template.objects[0].rect;
    assert!((r[2] - r[0] - dw).abs() < 1e-9 && (r[3] - r[1] - dh).abs() < 1e-9);
    // 逆向きのドラッグでも正規化される
    let mut doc = Document::new(Template::default(), "t", None);
    place(
        &mut doc,
        Tool::Value,
        (3.0, 2.0),
        (1.0, 1.0),
        &TableSpec::default(),
    );
    assert_eq!(doc.template.objects[0].rect, [1.0, 1.0, 3.0, 2.0]);
}

#[test]
fn place_row_selects_both_cells() {
    let mut doc = Document::new(Template::default(), "t", None);
    place(
        &mut doc,
        Tool::Row,
        (1.0, 1.0),
        (4.0, 1.5),
        &TableSpec::default(),
    );
    assert_eq!(doc.selection, [0, 1].into());
    let (a, b) = (doc.template.objects[0].rect, doc.template.objects[1].rect);
    assert!((a[2] - a[0] - 0.96).abs() < 1e-9, "名前側は幅の 32%");
    assert!((b[0] - a[2]).abs() < 1e-9, "値側は名前側の右に隣接");
}

// ----- 画面なしで show() を動かす -----

fn cap(rect: [f64; 4]) -> Object {
    Object::new(
        Body::Caption(tpl::CaptionBody::new("a", "", false, 12)),
        rect,
    )
}

fn pic(rect: [f64; 4]) -> Object {
    Object::new(Body::Picture(tpl::PictureBody::default()), rect)
}

fn locked(rect: [f64; 4]) -> Object {
    Object {
        tag_version: 1,
        kind: tpl::KIND_DRAW_OBJECT,
        link: 0,
        rect,
        body: Body::Passthrough(vec![0; 22]),
        trailer: None,
    }
}

struct Rig {
    h: Harness,
    doc: Document,
    view: View,
    st: CanvasState,
    tool: Tool,
}

impl Rig {
    /// 吸着を切って、座標どおりに動くようにした状態で始める
    fn new(objects: Vec<Object>) -> Self {
        let t = Template {
            objects,
            ..Template::default()
        };
        let view = View {
            snap_grid: false,
            snap_objects: false,
            ..View::default()
        };
        let mut rig = Self {
            h: Harness::new(),
            doc: Document::new(t, "t", None),
            view,
            st: CanvasState::default(),
            tool: Tool::Select,
        };
        rig.frame();
        rig
    }

    fn frame(&mut self) -> CanvasAction {
        let Self {
            h,
            doc,
            view,
            st,
            tool,
        } = self;
        let mut action = CanvasAction::None;
        h.frame(|ui| action = show(ui, doc, view, st, tool));
        action
    }

    /// インチ座標 → 画面座標
    fn at(&self, x: f64, y: f64) -> Pos2 {
        let ppi = PX_PER_INCH * self.view.zoom;
        pos2(RULER, RULER) + self.view.pan + vec2(x as f32 * ppi, y as f32 * ppi)
    }

    fn click(&mut self, p: Pos2) {
        self.h.pointer_to(p);
        self.frame();
        self.h.press(p);
        self.frame();
        self.h.release(p);
        self.frame();
    }

    /// 押す → 動かす → 離す を 1 フレームずつ
    fn drag(&mut self, a: Pos2, b: Pos2) {
        self.h.pointer_to(a);
        self.frame();
        self.h.press(a);
        self.frame();
        self.h.pointer_to(b);
        self.frame();
        self.h.release(b);
        self.frame();
    }

    fn rect_of(&self, i: usize) -> [f64; 4] {
        self.doc.template.objects[i].rect
    }
}

fn assert_rect(actual: [f64; 4], expected: [f64; 4]) {
    for k in 0..4 {
        assert!(
            (actual[k] - expected[k]).abs() < 2e-3,
            "{actual:?} != {expected:?}"
        );
    }
}

fn two_captions_and_picture() -> Vec<Object> {
    vec![
        cap([1.0, 1.0, 2.0, 1.5]),
        cap([3.0, 1.0, 4.0, 1.5]),
        pic([5.0, 1.0, 6.0, 2.0]),
    ]
}

#[test]
fn first_frame_fits_card_into_view() {
    let rig = Rig::new(vec![]);
    assert!(!rig.view.fit_pending);
    assert!(rig.view.zoom > 0.2 && rig.view.zoom <= 8.0);
    let frame = card_frame(&rig.doc.template);
    let far = rig.at(frame.width, frame.height);
    assert!(far.x <= rig.h.screen.right() && far.y <= rig.h.screen.bottom());
}

#[test]
fn click_selection() {
    let a = (1.5, 1.25);
    let b = (3.5, 1.25);
    let empty = (1.5, 3.0);
    let (none, shift, ctrl) = (Modifiers::NONE, Modifiers::SHIFT, Modifiers::COMMAND);
    // (クリックの並び（位置, 修飾キー）, 期待する選択)
    type Clicks = Vec<((f64, f64), Modifiers)>;
    let cases: Vec<(Clicks, Vec<usize>)> = vec![
        (vec![(a, none)], vec![0]),
        (vec![(a, none), (b, none)], vec![1]),
        // Ctrl+クリックは、個別に選択へ加える・外す
        (vec![(a, none), (b, ctrl)], vec![0, 1]),
        (vec![(a, none), (a, ctrl)], vec![]),
        // Shift+クリックは、起点の部品から、押した部品を含む矩形の中の部品までを選ぶ
        (vec![(a, none), (b, shift)], vec![0, 1]),
        (vec![(a, none), (a, shift)], vec![0]),
        // 何も無い所: 修飾なしは外す。Shift・Ctrl は選択を保つ
        (vec![(a, none), (empty, none)], vec![]),
        (vec![(a, none), (empty, shift)], vec![0]),
        (vec![(a, none), (empty, ctrl)], vec![0]),
    ];
    for (clicks, expected) in cases {
        let mut rig = Rig::new(two_captions_and_picture());
        for ((x, y), mods) in &clicks {
            rig.h.hold(*mods);
            let p = rig.at(*x, *y);
            rig.click(p);
            rig.h.wait(1.0);
        }
        let sel: Vec<usize> = rig.doc.selection.iter().copied().collect();
        assert_eq!(sel, expected, "{clicks:?}");
    }
}

#[test]
fn hover_over_object_and_handle_does_not_change_document() {
    let mut rig = Rig::new(two_captions_and_picture());
    let before = rig.doc.template.clone();
    let p = rig.at(1.5, 1.25);
    rig.h.pointer_to(p);
    rig.frame();
    rig.click(p);
    let corner = rig.at(2.0, 1.5);
    rig.h.pointer_to(corner);
    rig.frame();
    assert_eq!(rig.doc.template, before);
    assert!(!rig.doc.dirty);
}

#[test]
fn drag_moves_object_in_one_undo_step() {
    let mut rig = Rig::new(two_captions_and_picture());
    let before = rig.doc.template.clone();
    let (a, b) = (rig.at(1.5, 1.25), rig.at(2.0, 1.75));
    rig.drag(a, b);
    assert_rect(rig.rect_of(0), [1.5, 1.5, 2.5, 2.0]);
    assert_rect(rig.rect_of(1), [3.0, 1.0, 4.0, 1.5]);
    assert!(rig.doc.dirty);
    assert!(rig.st.status.is_none(), "ドラッグが終われば表示を消す");
    rig.doc.undo();
    assert_eq!(rig.doc.template, before);
}

#[test]
fn drag_moves_all_selected_objects() {
    let mut rig = Rig::new(two_captions_and_picture());
    rig.doc.selection = [0, 1].into();
    let (a, b) = (rig.at(1.5, 1.25), rig.at(1.5, 2.25));
    rig.drag(a, b);
    assert_rect(rig.rect_of(0), [1.0, 2.0, 2.0, 2.5]);
    assert_rect(rig.rect_of(1), [3.0, 2.0, 4.0, 2.5]);
    assert_rect(rig.rect_of(2), [5.0, 1.0, 6.0, 2.0]);
}

#[test]
fn shift_drag_locks_to_dominant_axis() {
    let mut rig = Rig::new(two_captions_and_picture());
    rig.h.hold(Modifiers::SHIFT);
    let (a, b) = (rig.at(1.5, 1.25), rig.at(2.0, 1.5));
    rig.drag(a, b);
    assert_rect(rig.rect_of(0), [1.5, 1.0, 2.5, 1.5]);
}

#[test]
fn drag_status_shows_moved_distance_while_dragging() {
    let mut rig = Rig::new(two_captions_and_picture());
    let (a, b) = (rig.at(1.5, 1.25), rig.at(2.0, 1.25));
    rig.h.pointer_to(a);
    rig.frame();
    rig.h.press(a);
    rig.frame();
    rig.h.pointer_to(b);
    rig.frame();
    let status = rig.st.status.clone().expect("移動量を出す");
    assert!(status.starts_with("移動 "), "{status}");
    rig.h.release(b);
    rig.frame();
    assert!(rig.st.status.is_none());
}

#[test]
fn drag_snaps_to_neighbor_edges_and_shows_guide() {
    let mut rig = Rig::new(two_captions_and_picture());
    rig.view.snap_objects = true;
    // 右端 2.0 を 2.96 まで動かすと、隣の左端 3.0 に吸い付く
    let (a, b) = (rig.at(1.5, 1.25), rig.at(2.46, 1.25));
    rig.h.pointer_to(a);
    rig.frame();
    rig.h.press(a);
    rig.frame();
    rig.h.pointer_to(b);
    rig.frame();
    assert!(rig.st.guides_x.contains(&3.0), "{:?}", rig.st.guides_x);
    rig.h.release(b);
    rig.frame();
    assert_rect(rig.rect_of(0), [2.0, 1.0, 3.0, 1.5]);
    // 離したフレームではまだ描かれ、次のフレームで消える
    rig.frame();
    assert!(rig.st.guides_x.is_empty(), "{:?}", rig.st.guides_x);
}

#[test]
fn drag_snaps_to_grid_when_enabled() {
    let mut rig = Rig::new(vec![cap([1.0, 1.0, 2.0, 1.5])]);
    rig.view.snap_grid = true;
    rig.view.grid_mm = 5.0;
    let step = 5.0 / MM_PER_INCH;
    let (a, b) = (rig.at(1.5, 1.25), rig.at(1.5 + 0.31, 1.25 + 0.31));
    rig.drag(a, b);
    let r = rig.rect_of(0);
    assert!(((r[0] / step).round() * step - r[0]).abs() < 1e-6, "{r:?}");
    assert!(((r[1] / step).round() * step - r[1]).abs() < 1e-6, "{r:?}");
}

#[test]
fn locked_object_cannot_be_dragged() {
    let mut rig = Rig::new(vec![locked([1.0, 1.0, 2.0, 2.0])]);
    let before = rig.doc.template.clone();
    let (a, b) = (rig.at(1.5, 1.5), rig.at(2.5, 2.5));
    rig.h.pointer_to(a);
    rig.frame();
    rig.h.press(a);
    rig.frame();
    rig.h.pointer_to(b);
    rig.frame();
    assert!(
        rig.st
            .status
            .as_deref()
            .is_some_and(|s| s.contains("本体の形式のまま"))
    );
    rig.h.release(b);
    rig.frame();
    assert_eq!(rig.doc.template, before);
    assert!(!rig.doc.dirty);
}

#[test]
fn alt_drag_duplicates_selection() {
    let mut rig = Rig::new(two_captions_and_picture());
    rig.h.hold(Modifiers::ALT);
    let (a, b) = (rig.at(1.5, 1.25), rig.at(1.5, 2.25));
    rig.drag(a, b);
    assert_eq!(rig.doc.template.objects.len(), 4);
    assert_rect(rig.rect_of(0), [1.0, 1.0, 2.0, 1.5]);
    assert_rect(rig.rect_of(3), [1.0, 2.0, 2.0, 2.5]);
    assert_eq!(rig.doc.selection, [3].into());
}

#[test]
fn resize_with_handles() {
    // (掴むハンドルの位置, 動かし先, 期待する矩形)
    let cases = [
        ((2.0, 1.5), (2.5, 2.0), [1.0, 1.0, 2.5, 2.0]),
        ((1.0, 1.0), (0.5, 0.5), [0.5, 0.5, 2.0, 1.5]),
        ((1.5, 1.5), (1.5, 2.0), [1.0, 1.0, 2.0, 2.0]),
        ((2.0, 1.25), (3.0, 1.25), [1.0, 1.0, 3.0, 1.5]),
        ((1.0, 1.25), (0.5, 1.25), [0.5, 1.0, 2.0, 1.5]),
        ((1.5, 1.0), (1.5, 0.5), [1.0, 0.5, 2.0, 1.5]),
    ];
    for (grab, to, expected) in cases {
        let mut rig = Rig::new(vec![cap([1.0, 1.0, 2.0, 1.5])]);
        rig.doc.selection = [0].into();
        rig.frame();
        let (a, b) = (rig.at(grab.0, grab.1), rig.at(to.0, to.1));
        rig.drag(a, b);
        assert_rect(rig.rect_of(0), expected);
    }
}

#[test]
fn resize_never_collapses_below_one_millimetre() {
    let mut rig = Rig::new(vec![cap([1.0, 1.0, 2.0, 1.5])]);
    rig.doc.selection = [0].into();
    rig.frame();
    let (a, b) = (rig.at(2.0, 1.5), rig.at(0.2, 0.2));
    rig.drag(a, b);
    let r = rig.rect_of(0);
    assert!(r[2] - r[0] >= 1.0 / MM_PER_INCH - 1e-6, "{r:?}");
    assert!(r[3] - r[1] >= 1.0 / MM_PER_INCH - 1e-6, "{r:?}");
}

#[test]
fn resize_snaps_edge_to_neighbor() {
    let mut rig = Rig::new(two_captions_and_picture());
    rig.view.snap_objects = true;
    rig.doc.selection = [0].into();
    rig.frame();
    let (a, b) = (rig.at(2.0, 1.25), rig.at(2.97, 1.25));
    rig.drag(a, b);
    assert_rect(rig.rect_of(0), [1.0, 1.0, 3.0, 1.5]);
}

#[test]
fn marquee_selects_enclosed_objects() {
    let mut rig = Rig::new(two_captions_and_picture());
    let (a, b) = (rig.at(0.5, 0.5), rig.at(4.5, 2.5));
    rig.drag(a, b);
    assert_eq!(rig.doc.selection, [0, 1].into());
    // Shift なら既存の選択に足す
    rig.h.hold(Modifiers::SHIFT);
    let (a, b) = (rig.at(4.8, 0.5), rig.at(6.5, 2.5));
    rig.drag(a, b);
    assert_eq!(rig.doc.selection, [0, 1, 2].into());
    // 何も囲まない範囲選択で選択が外れる
    rig.h.hold(Modifiers::NONE);
    let (a, b) = (rig.at(0.2, 3.0), rig.at(0.6, 3.5));
    rig.drag(a, b);
    assert!(rig.doc.selection.is_empty());
}

#[test]
fn tools_place_objects_by_dragging_and_return_to_select() {
    let cases = [
        (Tool::Picture, 1usize, 1usize),
        (Tool::Label, 1, 0),
        (Tool::Value, 1, 0),
        (Tool::Row, 2, 0),
    ];
    for (tool, added, pictures) in cases {
        let mut rig = Rig::new(vec![]);
        rig.tool = tool;
        let (a, b) = (rig.at(1.0, 1.0), rig.at(3.0, 1.5));
        rig.drag(a, b);
        assert_eq!(rig.doc.template.objects.len(), added, "{tool:?}");
        let n = rig
            .doc
            .template
            .objects
            .iter()
            .filter(|o| o.kind == KIND_PICTURE)
            .count();
        assert_eq!(n, pictures, "{tool:?}");
        assert_eq!(rig.tool, Tool::Select, "{tool:?}");
        assert!(rig.doc.dirty, "{tool:?}");
        if tool != Tool::Row {
            assert_rect(rig.rect_of(0), [1.0, 1.0, 3.0, 1.5]);
        }
    }
}

#[test]
fn click_with_tool_places_default_sized_object() {
    let mut rig = Rig::new(vec![]);
    rig.tool = Tool::Picture;
    let p = rig.at(1.0, 1.0);
    rig.click(p);
    assert_eq!(rig.doc.template.objects.len(), 1);
    let (dw, dh) = default_size(Tool::Picture, &TableSpec::default());
    let r = rig.rect_of(0);
    assert!((r[2] - r[0] - dw).abs() < 2e-3 && (r[3] - r[1] - dh).abs() < 2e-3);
    assert_eq!(rig.tool, Tool::Select);
}

#[test]
fn placing_drag_adds_object_only_on_release() {
    let mut rig = Rig::new(vec![]);
    rig.tool = Tool::Value;
    let (a, b) = (rig.at(1.0, 1.0), rig.at(2.0, 1.5));
    rig.h.pointer_to(a);
    rig.frame();
    rig.h.press(a);
    rig.frame();
    rig.h.pointer_to(b);
    rig.frame();
    assert!(rig.doc.template.objects.is_empty());
    rig.h.release(b);
    rig.frame();
    assert_eq!(rig.doc.template.objects.len(), 1);
}

#[test]
fn double_click_on_caption_requests_text_focus() {
    let mut rig = Rig::new(two_captions_and_picture());
    let p = rig.at(1.5, 1.25);
    rig.click(p);
    rig.click(p);
    assert!(rig.st.focus_text);
    assert_eq!(rig.doc.selection, [0].into());
    // 写真枠では何も起きない
    let mut rig = Rig::new(two_captions_and_picture());
    let p = rig.at(5.5, 1.5);
    rig.click(p);
    rig.click(p);
    assert!(!rig.st.focus_text);
}

#[test]
fn middle_button_drag_pans_the_view() {
    let mut rig = Rig::new(two_captions_and_picture());
    let before = rig.view.pan;
    let (a, b, c) = (pos2(400.0, 400.0), pos2(450.0, 430.0), pos2(480.0, 450.0));
    rig.h.pointer_to(a);
    rig.frame();
    rig.h.press_button(a, egui::PointerButton::Middle);
    rig.frame();
    // 動かし始めたフレームの位置が起点になるので、さらに動かして初めて画面が動く
    rig.h.pointer_to(b);
    rig.frame();
    rig.h.pointer_to(c);
    rig.frame();
    rig.h.release_button(c, egui::PointerButton::Middle);
    rig.frame();
    let moved = rig.view.pan - before;
    assert!(moved.x > 0.0 && moved.y > 0.0, "{moved:?}");
    assert!(rig.doc.template.objects.len() == 3 && !rig.doc.dirty);
}

#[test]
fn zoom_input_changes_zoom_around_pointer() {
    let mut rig = Rig::new(two_captions_and_picture());
    let before = rig.view.zoom;
    let p = rig.at(2.0, 1.0);
    rig.h.pointer_to(p);
    rig.frame();
    rig.h.push(egui::Event::Zoom(1.5));
    rig.frame();
    assert!(rig.view.zoom > before);
    let after = rig.at(2.0, 1.0);
    assert!((after - p).length() < 1.0, "ポインタ下の点は動かない");
    // 上限で止まる
    for _ in 0..20 {
        rig.h.push(egui::Event::Zoom(4.0));
        rig.frame();
    }
    assert!(rig.view.zoom <= 8.0);
}

#[test]
fn secondary_click_selects_hit_object() {
    let mut rig = Rig::new(two_captions_and_picture());
    let p = rig.at(3.5, 1.25);
    rig.h.pointer_to(p);
    rig.frame();
    rig.h.press_button(p, egui::PointerButton::Secondary);
    rig.frame();
    rig.h.release_button(p, egui::PointerButton::Secondary);
    let action = rig.frame();
    assert!(matches!(action, CanvasAction::None));
    assert_eq!(rig.doc.selection, [1].into());
}

#[test]
fn rendering_covers_every_object_kind() {
    let mut filled = tpl::CaptionBody::new("見出し", "写真タイトル", false, 12);
    filled.fmt[fmt_off::FILL] = 1;
    filled.border_style = None;
    let mut value = tpl::CaptionBody::new("", "撮影年月日", true, 12);
    value.fmt[fmt_off::HORIZONTAL] = 0;
    let objects = vec![
        pic([0.1, 0.1, 2.0, 1.5]),
        Object::new(Body::Caption(filled), [2.1, 0.1, 4.0, 0.4]),
        Object::new(Body::Caption(value), [4.1, 0.1, 5.0, 2.0]),
        locked([5.1, 0.1, 6.0, 1.0]),
        Object::new(Body::Draft(tpl::DraftBody::default()), [0.1, 2.1, 2.0, 3.5]),
    ];
    let mut rig = Rig::new(objects);
    for sample in [false, true] {
        rig.view.sample_values = sample;
        rig.doc.select_all();
        rig.frame();
    }
    rig.view.show_grid = false;
    rig.view.show_used = false;
    rig.frame();
}

#[test]
fn picture_frames_draw_every_shape_and_border() {
    // 形 × 太さの全部を描いて、落ちないこと（色も変えて、描画の分岐を一通り通す）
    let mut objects = Vec::new();
    for (i, shape) in tpl::PictureShape::ALL.into_iter().enumerate() {
        for (j, border) in tpl::PictureBorder::ALL.into_iter().enumerate() {
            let mut o = pic([
                0.1 + j as f64 * 1.2,
                0.1 + i as f64 * 1.2,
                1.1 + j as f64 * 1.2,
                1.1 + i as f64 * 1.2,
            ]);
            let Body::Picture(p) = &mut o.body else {
                unreachable!()
            };
            p.set_shape(shape);
            p.set_border(border);
            p.border_color = 0x0080ff;
            objects.push(o);
        }
    }
    let mut rig = Rig::new(objects);
    rig.frame();
    assert_eq!(rig.doc.template.objects.len(), 12);
}

#[test]
fn draft_label_is_clipped_to_its_frame() {
    // 文字より細い枠でも、ラベルは枠の外（隣の部品の上）へはみ出さない
    let frame = egui::Rect::from_min_size(egui::pos2(100.0, 100.0), egui::vec2(30.0, 200.0));
    let ctx = egui::Context::default();
    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
        let p = ui.ctx().layer_painter(egui::LayerId::background());
        super::draw::draw_draft(&p, frame, &tpl::DraftBody::default());
    });
    // 描画先（GPU）が無いので、フォントのテクスチャ更新は捨てる
    out.textures_delta.clear();
    let texts: Vec<_> = out
        .shapes
        .iter()
        .filter(|c| matches!(c.shape, egui::Shape::Text(_)))
        .collect();
    assert_eq!(texts.len(), 1);
    assert!(
        frame.contains_rect(texts[0].clip_rect),
        "{:?}",
        texts[0].clip_rect
    );
    let egui::Shape::Text(t) = &texts[0].shape else {
        unreachable!()
    };
    assert!(
        t.galley.rect.width() > frame.width(),
        "はみ出す長さの文字で確かめる"
    );
}

#[test]
fn shadow_offset_follows_counter_clockwise_degrees() {
    use super::draw::shadow_offset;
    // 実機の差分実験: 0 右 / 90 上 / 135 左上 / 270 下 / 既定の -45 は右下
    let cases = [
        (0, (1.0, 0.0)),
        (90, (0.0, -1.0)),
        (270, (0.0, 1.0)),
        (-45, (0.707, 0.707)),
        (135, (-0.707, -0.707)),
    ];
    for (angle, (x, y)) in cases {
        let v = shadow_offset(angle, 10.0);
        assert!((v.x - x * 10.0).abs() < 0.1, "{angle}: x={}", v.x);
        assert!((v.y - y * 10.0).abs() < 0.1, "{angle}: y={}", v.y);
    }
}

#[test]
fn caption_effects_are_drawn_for_every_kind() {
    // 効果なし・影付き・袋文字（太字・縦書き・距離 0 を含む）を描いて、落ちないこと
    let mut objects = Vec::new();
    for (i, effect) in tpl::TextEffect::ALL.into_iter().enumerate() {
        for (j, (bold, vertical, size)) in
            [(false, false, 7u16), (true, false, 0), (false, true, 30)]
                .into_iter()
                .enumerate()
        {
            let mut c = tpl::CaptionBody::new("あAbc", "", false, 18);
            c.fmt[fmt_off::EFFECT] = effect.byte();
            c.fmt[fmt_off::SHADOW_DISTANCE..fmt_off::SHADOW_DISTANCE + 2]
                .copy_from_slice(&size.to_le_bytes());
            c.fmt[fmt_off::OUTLINE_WIDTH..fmt_off::OUTLINE_WIDTH + 2]
                .copy_from_slice(&size.to_le_bytes());
            c.fmt[fmt_off::WEIGHT..fmt_off::WEIGHT + 4]
                .copy_from_slice(&(if bold { 700i32 } else { 400 }).to_le_bytes());
            c.fmt[fmt_off::HORIZONTAL] = !vertical as u8;
            objects.push(Object::new(
                Body::Caption(c),
                [
                    0.1 + j as f64 * 1.5,
                    0.1 + i as f64 * 1.5,
                    1.5 + j as f64 * 1.5,
                    1.5 + i as f64 * 1.5,
                ],
            ));
        }
    }
    let mut rig = Rig::new(objects);
    rig.frame();
    assert_eq!(rig.doc.template.objects.len(), 9);
}

#[test]
fn outline_offsets_fill_the_disk_without_gaps() {
    // (太さ px, 文字の線の太さ px)。最後は「4pt の点に 6 mm の縁」のような、文字に比べて極端に太い縁
    let cases = [
        (1.1f32, 3.1f32),
        (11.0, 3.1),
        (3.0, 0.4),
        (22.0, 0.52),
        (200.0, 0.52),
    ];
    for (w, spacing) in cases {
        let offsets = outline_offsets(w, spacing);
        let reach = w.min(spacing * 20.0);
        assert!(
            offsets.len() <= 1700,
            "w={w}: {} 個は多すぎる",
            offsets.len()
        );
        let farthest = offsets.iter().map(|o| o.length()).fold(0.0f32, f32::max);
        assert!(
            (farthest - reach).abs() < 1e-3,
            "w={w}: 外側 {farthest} / {reach}"
        );
        // 円の内側のどの点も、元の位置（原点）か複製のどれかから、線の太さ以内にある
        // = 隣り合う複製が重なり、元の字形から縁まで途切れない
        let steps = 90;
        for ri in 0..=steps {
            for ai in 0..steps {
                let r = reach * ri as f32 / steps as f32;
                let a = ai as f32 / steps as f32 * std::f32::consts::TAU;
                let p = egui::vec2(a.cos(), a.sin()) * r;
                let nearest = offsets
                    .iter()
                    .map(|o| (*o - p).length())
                    .fold(p.length(), f32::min);
                assert!(
                    nearest <= spacing,
                    "w={w} spacing={spacing}: ({:.2}, {:.2}) の最寄りが {nearest:.2}",
                    p.x,
                    p.y
                );
            }
        }
    }
    assert!(outline_offsets(0.0, 1.0).is_empty());
}

#[test]
fn table_tool_places_a_whole_table_in_the_dragged_rect() {
    let table = TableSpec {
        rows: crate::doc::rows_for_fields(&["工種", "種別"], &[]),
        label_pct: 25,
    };
    let mut doc = Document::new(Template::default(), "t", None);
    place(&mut doc, Tool::Table, (1.0, 1.0), (5.0, 2.0), &table);
    // 2 行 × 2 つ。行の高さは範囲 1 in ÷ 2、項目名の列は幅 4 in の 25%
    assert_eq!(doc.template.objects.len(), 4);
    let r = doc.template.objects[1].rect;
    assert_eq!(r, [2.0, 1.0, 5.0, 1.5]);
    assert_eq!(doc.selection.len(), 4);
    // クリックに近い小さなドラッグは、既定の大きさ（幅 70 mm、1 行 5 mm × 行数）
    let mut doc = Document::new(Template::default(), "t", None);
    place(&mut doc, Tool::Table, (1.0, 1.0), (1.0, 1.0), &table);
    let (dw, dh) = default_size(Tool::Table, &table);
    assert!((dw * MM_PER_INCH - 70.0).abs() < 1e-9);
    assert!((dh * MM_PER_INCH - 10.0).abs() < 1e-9);
    let r = doc.template.objects[1].rect;
    assert!((r[2] - (1.0 + dw)).abs() < 1e-9 && (r[3] - (1.0 + dh / 2.0)).abs() < 1e-9);
}

#[test]
fn starter_labels_fit_on_one_line_in_their_rows_for_every_division() {
    // 「任意」で選べる全分割（1〜10 × 1〜10、両方の向き）で、項目名が折り返されず行の高さに収まる（折り返すと後半が欠ける）。
    // 描画（draw_caption_text）と同じフォント・行間で、1 pt = 1 px として測る。左右の余白は、実機（本体）で測った
    // 上限（4.9pt）を使う（このアプリの描画の 2.83pt より厳しい。本体は 4×5 縦の 63pt の列で、60pt の「写真タイトル」を折り返した）
    let mut h = Harness::new();
    crate::install_fonts(&h.ctx);
    h.frame(|_| {});
    let divisions = (1..=10u16).flat_map(|c| {
        (1..=10u16).flat_map(move |r| [true, false].map(move |portrait| (c, r, portrait)))
    });
    for (cols, rows, portrait) in divisions {
        let t = crate::doc::starter_template(tpl::Header {
            cols,
            rows,
            orientation: portrait as u32,
            ..tpl::Header::default()
        });
        let name = format!("{cols}x{rows} portrait={portrait}");
        let mut checked = 0;
        h.frame(|ui| {
            for o in &t.objects {
                let Body::Caption(c) = &o.body else { continue };
                if c.is_value != 0 {
                    continue;
                }
                let r = o.normalized();
                let (w_pt, h_pt) = ((r[2] - r[0]) * 72.0, (r[3] - r[1]) * 72.0);
                const REAL_APP_PAD_W_PT: f32 = 4.9;
                let px = tpl::read_fmt_u16(&c.fmt, fmt_off::SIZE).max(1) as f64 as f32;
                let line_pct = tpl::read_fmt_u16(&c.fmt, fmt_off::LINE_SPACE) as f32;
                let mut job = egui::text::LayoutJob::default();
                job.append(
                    &c.text.to_string_lossy(),
                    0.0,
                    egui::TextFormat {
                        font_id: egui::FontId::new(px, font_family(&tpl::fixed_to_string(&c.face))),
                        line_height: Some(px * (1.0 + line_pct / 100.0) * 1.05),
                        ..Default::default()
                    },
                );
                job.wrap.max_width = (w_pt as f32 - REAL_APP_PAD_W_PT).max(1.0);
                let galley = ui.painter().layout_job(job);
                let label = c.text.to_string_lossy();
                assert_eq!(galley.rows.len(), 1, "{name}: 「{label}」が折り返された");
                assert!(
                    galley.size().y <= h_pt as f32,
                    "{name}: 「{label}」の高さ {} が行の高さ {h_pt} を超える",
                    galley.size().y
                );
                checked += 1;
            }
        });
        assert_eq!(checked, 5, "{name}");
    }
}

#[test]
fn cm_value_preview_label_and_draw_cover_all_layouts() {
    let make = |text: &str, layout: u32| tpl::CmValueBody {
        text: tpl::SjisString::from_str(text),
        c0: 0,
        count: 1,
        design_color: 0,
        actual_color: 0,
        border_color: 0,
        face: tpl::string_to_fixed(tpl::DEFAULT_FACE),
        fmt: tpl::default_format(12),
        layout,
        name_style: 0,
        has_border: 1,
        border_weight: 0,
        x144: 0,
        ext: None,
    };

    let cases = [
        ("", 0, "▦ 施工管理値（項目ごと）"),
        ("0", 1, "▦ 施工管理値（横）"),
        ("出来形", 2, "▦ 出来形（縦）"),
        ("0", 99, "▦ 施工管理値（形式 99）"),
    ];
    for (text, layout, expected) in cases {
        let body = make(text, layout);
        assert_eq!(super::draw::cm_value_preview_label(&body), expected);
    }

    let mut t = Template::default();
    t.objects.push(Object::new(
        Body::CmValue(make("0", 0)),
        [0.1, 0.1, 2.0, 0.8],
    ));
    t.objects.push(Object::new(
        Body::CmValue(make("0", 1)),
        [0.1, 1.0, 2.0, 1.7],
    ));
    t.objects.push(Object::new(
        Body::CmValue(make("0", 2)),
        [0.1, 1.9, 2.0, 2.6],
    ));
    t.objects.push(Object::new(
        Body::CmValue(make("0", 99)),
        [0.1, 2.8, 0.15, 2.85],
    ));
    let mut doc = Document::new(t, "cm", None);
    let mut view = View::default();
    let mut st = CanvasState::default();
    let mut tool = Tool::Select;
    let mut h = Harness::new();
    h.frame(|ui| {
        show(ui, &mut doc, &mut view, &mut st, &mut tool);
    });
}

#[test]
fn place_cm_value_tool_uses_default_colors_and_roundtrips() {
    let mut doc = Document::new(Template::default(), "cm-place", None);
    let table = TableSpec::default();
    place(&mut doc, Tool::CmValue, (0.5, 0.5), (0.5, 0.5), &table);
    assert_eq!(doc.template.objects.len(), 1);
    let obj = &doc.template.objects[0];
    assert_eq!(obj.kind, tpl::KIND_CM_VALUE);
    assert_eq!(obj.tag_version, 2);
    let Body::CmValue(c) = &obj.body else {
        panic!("expected CmValue");
    };
    assert_eq!(c.design_color, tpl::CM_DEFAULT_DESIGN_COLOR);
    assert_eq!(c.actual_color, tpl::CM_DEFAULT_ACTUAL_COLOR);
    assert_eq!(c.layout_kind(), Some(tpl::CmValueLayout::Horizontal));
    assert_eq!(
        c.name_style_kind(),
        Some(tpl::CmValueNameStyle::NameAndSymbol)
    );
    assert!(c.ext.is_some());

    // バイナリ往復一致
    let bytes = doc.template.to_bytes();
    let parsed = Template::parse(&bytes).expect("roundtrip new CmValue");
    assert_eq!(parsed.objects[0], doc.template.objects[0]);
}

#[test]
fn place_draft_tool_adds_a_draft_frame_that_roundtrips() {
    let mut doc = Document::new(Template::default(), "draft-place", None);
    let table = TableSpec::default();
    // クリックなら既定の大きさ（写真枠と同じ 80 × 60 mm）
    place(&mut doc, Tool::Draft, (0.5, 0.5), (0.5, 0.5), &table);
    // ドラッグなら、その範囲
    place(&mut doc, Tool::Draft, (1.0, 3.0), (3.0, 4.0), &table);
    assert_eq!(doc.template.objects.len(), 2);
    let first = &doc.template.objects[0];
    assert_eq!(first.kind, tpl::KIND_DRAFT);
    assert_eq!(first.tag_version, 1);
    assert!(!first.is_passthrough());
    assert_eq!(first.body, Body::Draft(tpl::DraftBody::default()));
    let mm = |v: f64| v / tpl::MM_PER_INCH;
    assert!((first.rect[2] - first.rect[0] - mm(80.0)).abs() < 1e-9);
    assert!((first.rect[3] - first.rect[1] - mm(60.0)).abs() < 1e-9);
    assert_eq!(doc.template.objects[1].rect, [1.0, 3.0, 3.0, 4.0]);
    assert_eq!(doc.selection, [1].into());
    let second = tpl::DraftBody {
        index: 1,
        ..tpl::DraftBody::default()
    };
    assert_eq!(super::draw::draft_label(&second), "参考図 2枚目");

    let bytes = doc.template.to_bytes();
    let parsed = Template::parse(&bytes).expect("roundtrip new draft");
    assert_eq!(parsed.objects, doc.template.objects);

    // 置いた 1 つは「元に戻す」1 回で消える
    doc.undo();
    assert_eq!(doc.template.objects.len(), 1);
}

#[test]
fn draw_shapes_and_patterns_covers_all_variants() {
    let mut objects = Vec::new();
    for (idx, &kind) in tpl::ShapeKind::EDITABLE_SHAPES.iter().enumerate() {
        let x = 0.2 + idx as f64 * 0.6;
        let mut body = tpl::ShapeBody::new(kind);
        body.base.pen_width = 2;
        body.base.pen_width_y = 2;
        body.base.brush = 1;
        body.base.brush_color = 0x00ff_0000;
        objects.push(Object::new(Body::Shape(body), [x, 0.2, x + 0.5, 0.7]));
    }
    let mut poly = tpl::PolyBody::triangle_in([0.2, 1.0, 1.2, 1.8]);
    poly.base.brush = 1;
    poly.base.brush_color = 0x0000_ff00;
    objects.push(Object::new(Body::Poly(poly), [0.2, 1.0, 1.2, 1.8]));
    for (idx, kind) in tpl::PatternKind::ALL.into_iter().enumerate() {
        let x = 1.5 + idx as f64 * 0.6;
        objects.push(Object::new(
            Body::Picture(tpl::PictureBody::new_pattern(
                kind,
                idx as u8 * 3,
                0x0000_00ff,
            )),
            [x, 1.0, x + 0.5, 1.5],
        ));
    }
    let rig = Rig::new(objects);
    assert_eq!(rig.doc.template.objects.len(), 12);
}

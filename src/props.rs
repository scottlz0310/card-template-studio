//! 右側のプロパティ欄。値を変えたら Document::checkpoint で「元に戻す」に積む。

use crate::doc::{
    CONSTRUCTION_FIELDS, Document, KNOWN_FIELDS, is_construction_field, label_text_follows_field,
};
use crate::layout::{self, card_frame};
use crate::layout_picker;
use crate::tpl::{self, Body, Fmt, MM_PER_INCH, SjisString, fmt_off};
use egui::RichText;

pub const FACES: &[&str] = &[
    "メイリオ",
    "游ゴシック",
    "游明朝",
    "ＭＳ Ｐゴシック",
    "ＭＳ ゴシック",
    "ＭＳ Ｐ明朝",
    "ＭＳ 明朝",
];

pub(crate) fn show_field_combo_items(ui: &mut egui::Ui, v: &mut String, include_none: bool) {
    if include_none {
        ui.selectable_value(v, String::new(), "（なし）");
    }
    ui.label(RichText::new("── 写真情報 ──").small().weak());
    for f in KNOWN_FIELDS {
        ui.selectable_value(v, (*f).to_string(), *f);
    }
    ui.separator();
    ui.label(RichText::new("── 工事情報 ──").small().weak());
    for f in CONSTRUCTION_FIELDS {
        ui.selectable_value(v, (*f).to_string(), *f);
    }
}

pub const FONT_SIZE_MIN: u16 = 4;
pub const FONT_SIZE_MAX: u16 = 96;
pub const FONT_SIZE_PRESETS: &[u16] = &[8, 9, 10, 11, 12, 14, 16, 18, 20, 24, 28, 36, 48, 72];

/// 画面から変えてよい書式の位置と長さ。ここに無いバイト（意味が未確定）は決して書き換えない
const EDITABLE_FIELDS: &[(usize, usize)] = &[
    (fmt_off::ITALIC, 1),
    (fmt_off::STRIKE, 1),
    (fmt_off::UNDERLINE, 1),
    (fmt_off::HORIZONTAL, 1),
    (fmt_off::WRAP, 1),
    (fmt_off::ALIGN, 1),
    (fmt_off::FILL, 1),
    (fmt_off::SIZE, 2),
    (fmt_off::LINE_SPACE, 2),
    (fmt_off::CHAR_SPACE, 2),
    (fmt_off::WEIGHT, 4),
    (fmt_off::TEXT_COLOR, 4),
    (fmt_off::BG_COLOR, 4),
    (fmt_off::EFFECT, 1),
    (fmt_off::SHADOW_DISTANCE, 2),
    (fmt_off::OUTLINE_WIDTH, 2),
    (fmt_off::SHADOW_ANGLE, 4),
    (fmt_off::SHADOW_COLOR, 4),
    (fmt_off::OUTLINE_COLOR, 4),
];

/// 見出しを出し、その id を返す（直下のウィジェットの名前に結び付けるため）
fn section(ui: &mut egui::Ui, title: &str) -> egui::Id {
    ui.add_space(6.0);
    let accent = crate::theme::Colors::of_ui(ui).accent_text;
    let id = ui.label(RichText::new(title).strong().color(accent)).id;
    ui.separator();
    id
}

fn mm_drag(ui: &mut egui::Ui, v: &mut f64, label: &str) -> bool {
    let mut mm = *v * MM_PER_INCH;
    let r = ui.add(
        egui::DragValue::new(&mut mm)
            .speed(0.1)
            .max_decimals(1)
            .prefix(label)
            .suffix(" mm"),
    );
    if r.changed() {
        *v = mm / MM_PER_INCH;
        true
    } else {
        false
    }
}

/// 色のボタン（押すと、代表的な色のパレットが開く。#64）。TPL の色（COLORREF）と RGB を変換する
fn color_button(ui: &mut egui::Ui, c: &mut u32) -> bool {
    let mut rgb = tpl::colorref_rgb(*c);
    if crate::palette::color_button(ui, &mut rgb) {
        *c = tpl::rgb_colorref(rgb);
        true
    } else {
        false
    }
}

/// cp932 で表せない文字（絵文字など）を受け付けない文字入力。そうした文字が入る変更は取り消し、
/// その場に警告を出す（受け付けた後に別の文字列へ置き換えて黙って保存することはしない。#16）
pub(crate) fn sjis_text_edit(
    ui: &mut egui::Ui,
    id: (&'static str, usize),
    v: &mut String,
    add: impl FnOnce(&mut egui::Ui, &mut String) -> egui::Response,
) -> egui::Response {
    let id = ui.make_persistent_id(("sjis-rejected", id));
    let before = v.clone();
    let r = add(ui, v);
    if r.changed() {
        let rejected = tpl::sjis_unmappable(v);
        if rejected {
            *v = before;
        }
        ui.data_mut(|d| d.insert_temp(id, rejected));
    } else if !r.has_focus() {
        ui.data_mut(|d| d.remove_temp::<bool>(id));
    }
    if ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false) {
        ui.colored_label(
            crate::theme::Colors::of_ui(ui).error,
            "本体で扱えない文字（cp932 に無い文字）は入力できません",
        );
    }
    r
}

/// 一時的に編集した値を、変わったときだけ書き戻す
fn edit<T: Clone + PartialEq>(
    doc: &mut Document,
    key: &str,
    get: impl Fn(&Document) -> T,
    set: impl FnOnce(&mut Document, T),
    ui_fn: impl FnOnce(&mut T),
) {
    let before = get(doc);
    let mut v = before.clone();
    ui_fn(&mut v);
    if v != before {
        doc.checkpoint(Some(key));
        set(doc, v);
    }
}

pub fn show(ui: &mut egui::Ui, doc: &mut Document, focus_text: &mut bool) {
    let sel: Vec<usize> = doc.selection.iter().copied().collect();
    match sel.as_slice() {
        [] => card_props(ui, doc),
        [i] => object_props(ui, doc, *i, focus_text),
        many => {
            ui.label(RichText::new(format!("{} 個を選択中", many.len())).heading());
            ui.label("下の「配置」でまとめて揃えられます。共通の書式もここで変えられます。");
            multi_props(ui, doc);
        }
    }
}

fn card_props(ui: &mut egui::Ui, doc: &mut Document) {
    ui.label(RichText::new("カード全体").heading());
    let frame = card_frame(&doc.template);
    section(ui, "レイアウト");
    let h = doc.template.header.clone();
    let mut choice = (h.cols, h.rows, h.is_portrait());
    layout_picker::show(ui, "layout", &mut choice);
    if choice != (h.cols, h.rows, h.is_portrait()) {
        doc.set_layout(choice.0, choice.1, choice.2);
    }
    ui.label(format!(
        "保存先フォルダ名: {}",
        doc.template.header.folder_name()
    ));
    ui.label(format!(
        "カードの大きさ: {:.1} × {:.1} mm（A4÷分割数）",
        frame.width * MM_PER_INCH,
        frame.height * MM_PER_INCH,
    ));
    if let Some(m) = layout::measured(&doc.template.header) {
        ui.label(
            RichText::new(format!(
                "緑の点線 = 既存テンプレート {} 個で使われていた配置範囲",
                m.samples
            ))
            .small()
            .color(crate::theme::Colors::of_ui(ui).ok),
        );
    }

    section(ui, "色");
    ui.horizontal(|ui| {
        ui.label("背景色");
        let mut c = doc.template.card_color;
        if color_button(ui, &mut c) {
            doc.checkpoint(Some("card-color"));
            doc.template.card_color = c;
        }
    });

    section(ui, "ファイルの情報");
    egui::Grid::new("hdr").num_columns(2).show(ui, |ui| {
        ui.label("形式の版");
        ui.label(format!(
            "{}.{}（保存時 {}.{}）",
            h.version,
            h.sub_version,
            h.version,
            doc.template.required_sub_version()
        ));
        ui.end_row();
        ui.label("入力区分");
        ui.label(h.enter_kind.to_string());
        ui.end_row();
        ui.label("部品の数");
        ui.label(doc.template.objects.len().to_string());
        ui.end_row();
    });
    let locked = doc
        .template
        .objects
        .iter()
        .filter(|o| o.is_passthrough())
        .count();
    if locked > 0 {
        ui.label(
            RichText::new(format!(
                "🔒 {locked} 個の図形・部品は本体の形式のまま保持しています（編集不可）"
            ))
            .small(),
        );
    }
}

fn geometry(ui: &mut egui::Ui, doc: &mut Document, i: usize) {
    section(ui, "位置と大きさ");
    let locked = doc.template.objects[i].is_passthrough();
    ui.add_enabled_ui(!locked, |ui| {
        let n = doc.template.objects[i].normalized();
        let mut x = n[0];
        let mut y = n[1];
        let mut w = n[2] - n[0];
        let mut h = n[3] - n[1];
        let mut changed = false;
        egui::Grid::new("geom")
            .num_columns(2)
            .spacing([8.0, 4.0])
            .show(ui, |ui| {
                changed |= mm_drag(ui, &mut x, "X ");
                changed |= mm_drag(ui, &mut y, "Y ");
                ui.end_row();
                changed |= mm_drag(ui, &mut w, "幅 ");
                changed |= mm_drag(ui, &mut h, "高さ ");
                ui.end_row();
            });
        if changed {
            doc.checkpoint(Some(&format!("geom-{i}")));
            let min = 1.0 / MM_PER_INCH;
            doc.template.objects[i].set_rect([x, y, x + w.max(min), y + h.max(min)]);
        }
    });
}

fn object_props(ui: &mut egui::Ui, doc: &mut Document, i: usize, focus_text: &mut bool) {
    let label = doc.template.objects[i].kind_label();
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).heading());
        ui.label(RichText::new(format!("#{}", i + 1)).weak());
    });
    geometry(ui, doc, i);
    let pictures = doc
        .template
        .objects
        .iter()
        .filter(|o| o.is_photo_frame())
        .count() as u32;
    match &doc.template.objects[i].body {
        Body::Caption(_) => {
            caption_props(ui, doc, i, pictures, focus_text);
            add_row_button(ui, doc);
        }
        Body::Picture(p) if p.is_pattern() => pattern_props(ui, doc, i),
        Body::Picture(_) => picture_props(ui, doc, i),
        Body::CmValue(_) => cm_value_props(ui, doc, i, focus_text),
        Body::Draft(_) => draft_props(ui, doc, i),
        Body::Shape(_) => shape_props(ui, doc, i),
        Body::Poly(_) => poly_props(ui, doc, i),
        Body::Passthrough(_) => {
            section(ui, "保持のみ");
            ui.label("🔒 この部品は、本体で作られたままのバイト列を保持して書き戻します。");
            ui.label("位置・大きさ・中身は変更できません（本体側で編集してください）。");
        }
    }
}

fn pattern_props(ui: &mut egui::Ui, doc: &mut Document, i: usize) {
    section(ui, "パターン");
    edit(
        doc,
        &format!("pat-kind-{i}"),
        |d| {
            picture_ref(d, i)
                .pattern_kind()
                .unwrap_or(tpl::PatternKind::Arrow1)
        },
        |d, v| {
            let p = picture_mut(d, i);
            let dir = p.pattern_dir();
            p.set_pattern(v, dir);
        },
        |v| {
            ui.horizontal(|ui| {
                let label = ui.label("種類");
                egui::ComboBox::from_id_salt(("pat-kind", i))
                    .selected_text(v.label())
                    .show_ui(ui, |ui| {
                        for k in tpl::PatternKind::ALL {
                            ui.selectable_value(v, k, k.label());
                        }
                    })
                    .response
                    .labelled_by(label.id);
            });
        },
    );
    let dir = picture_ref(doc, i).pattern_dir();
    ui.horizontal(|ui| {
        ui.label(format!("向き（{:.1}°）", dir as f32 * 22.5));
        if ui.button("左回転").clicked() {
            doc.checkpoint(Some(&format!("pat-dir-{i}")));
            let p = picture_mut(doc, i);
            let kind = p.pattern_kind().unwrap_or(tpl::PatternKind::Arrow1);
            p.set_pattern(kind, (dir + 15) % 16);
        }
        if ui.button("右回転").clicked() {
            doc.checkpoint(Some(&format!("pat-dir-{i}")));
            let p = picture_mut(doc, i);
            let kind = p.pattern_kind().unwrap_or(tpl::PatternKind::Arrow1);
            p.set_pattern(kind, (dir + 1) % 16);
        }
    });
    edit(
        doc,
        &format!("pat-col-{i}"),
        |d| picture_ref(d, i).border_color,
        |d, v| picture_mut(d, i).border_color = v,
        |v| {
            ui.horizontal(|ui| {
                ui.label("表示色");
                color_button(ui, v);
            });
        },
    );
}

fn shape_ref(doc: &Document, i: usize) -> &tpl::ShapeBody {
    match &doc.template.objects[i].body {
        Body::Shape(s) => s,
        _ => unreachable!("図形ではない"),
    }
}

fn shape_mut(doc: &mut Document, i: usize) -> &mut tpl::ShapeBody {
    match &mut doc.template.objects[i].body {
        Body::Shape(s) => s,
        _ => unreachable!("図形ではない"),
    }
}

fn poly_ref(doc: &Document, i: usize) -> &tpl::PolyBody {
    match &doc.template.objects[i].body {
        Body::Poly(p) => p,
        _ => unreachable!("多角形ではない"),
    }
}

fn draw_base_ref(doc: &Document, i: usize) -> &tpl::DrawBase {
    match &doc.template.objects[i].body {
        Body::Shape(s) => &s.base,
        Body::Poly(p) => &p.base,
        _ => unreachable!("図形ではない"),
    }
}

fn draw_base_mut(doc: &mut Document, i: usize) -> &mut tpl::DrawBase {
    match &mut doc.template.objects[i].body {
        Body::Shape(s) => &mut s.base,
        Body::Poly(p) => &mut p.base,
        _ => unreachable!("図形ではない"),
    }
}

fn shape_props(ui: &mut egui::Ui, doc: &mut Document, i: usize) {
    section(ui, "図形");
    edit(
        doc,
        &format!("shape-kind-{i}"),
        |d| shape_ref(d, i).shape_kind(),
        |d, v| d.template.objects[i].set_shape_kind(v),
        |v| {
            ui.horizontal(|ui| {
                let label = ui.label("形");
                egui::ComboBox::from_id_salt(("shape-kind", i))
                    .selected_text(v.label())
                    .show_ui(ui, |ui| {
                        for &k in tpl::ShapeKind::EDITABLE_SHAPES {
                            ui.selectable_value(v, k, k.label());
                        }
                    })
                    .response
                    .labelled_by(label.id);
            });
        },
    );
    let kind = shape_ref(doc, i).shape_kind();
    draw_base_props(ui, doc, i, kind.supports_fill());
    if kind == tpl::ShapeKind::RoundRect {
        section(ui, "角丸");
        let cur = shape_ref(doc, i).round.0;
        let mut pct = (cur * 100.0).round();
        ui.horizontal(|ui| {
            let label = ui.label("角丸の割合");
            let r = ui
                .add(
                    egui::DragValue::new(&mut pct)
                        .range(0.0..=100.0)
                        .suffix(" %"),
                )
                .labelled_by(label.id);
            if r.changed() {
                doc.checkpoint(Some(&format!("shape-round-{i}")));
                let ratio = (pct / 100.0).clamp(0.0, 1.0);
                shape_mut(doc, i).round = (ratio, ratio);
            }
        });
    }
}

fn poly_props(ui: &mut egui::Ui, doc: &mut Document, i: usize) {
    section(ui, "多角形");
    let count = poly_ref(doc, i).points.len();
    ui.label(format!(
        "頂点数: {count} 点（ドラッグ移動・リサイズで頂点も追従します）"
    ));
    draw_base_props(ui, doc, i, true);
}

fn draw_base_props(ui: &mut egui::Ui, doc: &mut Document, i: usize, supports_fill: bool) {
    section(ui, "線と塗り");
    edit(
        doc,
        &format!("shape-pen-{i}"),
        |d| draw_base_ref(d, i).pen != 0,
        |d, v| draw_base_mut(d, i).pen = v as u32,
        |v| {
            ui.checkbox(v, "線を描く");
        },
    );
    if draw_base_ref(doc, i).pen != 0 {
        let cur_w = draw_base_ref(doc, i).pen_width;
        let mut w = cur_w;
        ui.horizontal(|ui| {
            let label = ui.label("線の太さ");
            let r = ui
                .add(egui::DragValue::new(&mut w).range(1..=50).suffix(" pt"))
                .labelled_by(label.id);
            if r.changed() {
                doc.checkpoint(Some(&format!("shape-pen-w-{i}")));
                let b = draw_base_mut(doc, i);
                b.pen_width = w;
                b.pen_width_y = w;
            }
        });
        ui.horizontal(|ui| {
            for preset in [1, 2, 4, 6, 8] {
                if ui
                    .selectable_label(cur_w == preset, format!("{preset}pt"))
                    .clicked()
                    && cur_w != preset
                {
                    doc.checkpoint(Some(&format!("shape-pen-w-{i}")));
                    let b = draw_base_mut(doc, i);
                    b.pen_width = preset;
                    b.pen_width_y = preset;
                }
            }
        });
        edit(
            doc,
            &format!("shape-pen-col-{i}"),
            |d| draw_base_ref(d, i).pen_color,
            |d, v| draw_base_mut(d, i).pen_color = v,
            |v| {
                ui.horizontal(|ui| {
                    ui.label("線の色");
                    color_button(ui, v);
                });
            },
        );
    }
    if supports_fill {
        edit(
            doc,
            &format!("shape-brush-{i}"),
            |d| draw_base_ref(d, i).brush != 0,
            |d, v| draw_base_mut(d, i).brush = v as u32,
            |v| {
                ui.checkbox(v, "中塗り");
            },
        );
        if draw_base_ref(doc, i).brush != 0 {
            edit(
                doc,
                &format!("shape-brush-col-{i}"),
                |d| draw_base_ref(d, i).brush_color,
                |d, v| draw_base_mut(d, i).brush_color = v,
                |v| {
                    ui.horizontal(|ui| {
                        ui.label("塗りの色");
                        color_button(ui, v);
                    });
                },
            );
        }
    }
}

fn draft_props(ui: &mut egui::Ui, doc: &mut Document, i: usize) {
    section(ui, "参考図");
    ui.label(
        "アルバムで、この枠のあるカードに参考図を結び付けた写真を貼ると、参考図が入ります。下の枚目は、本体のプレビューに「参考図 n枚目」と表示される値です（写真に複数の参考図を結び付けたとき、どの図が入るかは本体で未確認です）。",
    );
    edit(
        doc,
        &format!("draft-index-{i}"),
        |d| draft_ref(d, i).index as u64 + 1,
        |d, v| draft_mut(d, i).index = (v - 1) as u32,
        |v| {
            ui.horizontal(|ui| {
                let label = ui.label("表示する参考図");
                ui.add(
                    egui::DragValue::new(v)
                        .range(1..=u32::MAX as u64 + 1)
                        .suffix(" 枚目"),
                )
                .labelled_by(label.id);
            });
        },
    );
    ui.label("「工事全体の参考図」はテンプレートに保存されません（本体がテンプレートの登録時に除きます）。");
}

fn draft_ref(doc: &Document, i: usize) -> &tpl::DraftBody {
    match &doc.template.objects[i].body {
        Body::Draft(d) => d,
        _ => unreachable!("参考図ではない"),
    }
}

fn draft_mut(doc: &mut Document, i: usize) -> &mut tpl::DraftBody {
    match &mut doc.template.objects[i].body {
        Body::Draft(d) => d,
        _ => unreachable!("参考図ではない"),
    }
}

fn picture_mut(doc: &mut Document, i: usize) -> &mut tpl::PictureBody {
    match &mut doc.template.objects[i].body {
        Body::Picture(p) => p,
        _ => unreachable!("写真枠ではありません"),
    }
}

fn picture_ref(doc: &Document, i: usize) -> &tpl::PictureBody {
    match &doc.template.objects[i].body {
        Body::Picture(p) => p,
        _ => unreachable!("写真枠ではありません"),
    }
}

fn picture_props(ui: &mut egui::Ui, doc: &mut Document, i: usize) {
    section(ui, "写真枠");
    let no = doc.template.objects[..=i]
        .iter()
        .filter(|o| o.is_photo_frame())
        .count();
    ui.label(format!(
        "カード内の {no} 枚目の写真です。アルバムで写真を貼るとここに入ります。"
    ));

    section(ui, "形と枠線");
    edit(
        doc,
        &format!("pshape-{i}"),
        |d| picture_ref(d, i).shape(),
        |d, v| picture_mut(d, i).set_shape(v),
        |v| {
            ui.horizontal(|ui| {
                ui.label("形");
                for s in tpl::PictureShape::ALL {
                    ui.selectable_value(v, s, s.label());
                }
            });
        },
    );
    edit(
        doc,
        &format!("pborder-{i}"),
        |d| {
            let p = picture_ref(d, i);
            (p.border(), p.border_color)
        },
        |d, (border, col)| {
            let p = picture_mut(d, i);
            p.set_border(border);
            p.border_color = col;
        },
        |(border, col)| {
            ui.horizontal(|ui| {
                ui.label("枠線の太さ");
                for b in tpl::PictureBorder::ALL {
                    ui.selectable_value(border, b, b.label());
                }
            });
            if *border != tpl::PictureBorder::None {
                ui.horizontal(|ui| {
                    ui.label("枠線の色");
                    color_button(ui, col);
                });
            }
        },
    );
    ui.label(
        RichText::new("写真枠のその他の設定は、元のファイルの値をそのまま保持します。")
            .small()
            .weak(),
    );
}

fn cm_value_mut(doc: &mut Document, i: usize) -> &mut tpl::CmValueBody {
    match &mut doc.template.objects[i].body {
        Body::CmValue(c) => c,
        _ => unreachable!("施工管理値ではありません"),
    }
}

fn cm_value_ref(doc: &Document, i: usize) -> &tpl::CmValueBody {
    match &doc.template.objects[i].body {
        Body::CmValue(c) => c,
        _ => unreachable!("施工管理値ではありません"),
    }
}

fn cm_value_layout_selector(ui: &mut egui::Ui, current: &mut Option<tpl::CmValueLayout>) {
    ui.label("表示形式");
    ui.horizontal_wrapped(|ui| {
        for layout in tpl::CmValueLayout::ALL {
            ui.selectable_value(current, Some(layout), layout.label());
        }
    });
}

/// 文字サイズ（`－` / `DragValue` / `＋` / 定番サイズドロップダウン）の共通 UI。
/// 返り値は `(サイズが変わったか, 定番サイズを明示選択したか)`。
fn font_size_controls(
    ui: &mut egui::Ui,
    id_salt: (&'static str, usize),
    f: &mut Fmt,
) -> (bool, bool) {
    let mut size_changed = false;
    let mut explicit_size_set = false;
    ui.horizontal(|ui| {
        let size_label = ui.label("大きさ");
        let mut size = f.u16(fmt_off::SIZE);
        let can_dec = size > FONT_SIZE_MIN;
        let dec = ui
            .add_enabled(can_dec, egui::Button::new("－"))
            .on_hover_text("文字サイズを小さくする（-1 pt）");
        if dec.clicked() {
            size = size.saturating_sub(1).max(FONT_SIZE_MIN);
            size_changed = true;
        }
        dec.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, can_dec, "文字サイズを小さくする")
        });
        if ui
            .add(
                egui::DragValue::new(&mut size)
                    .range(FONT_SIZE_MIN..=FONT_SIZE_MAX)
                    .clamp_existing_to_range(false)
                    .suffix(" pt"),
            )
            .labelled_by(size_label.id)
            .changed()
        {
            size_changed = true;
        }
        let can_inc = size < FONT_SIZE_MAX;
        let inc = ui
            .add_enabled(can_inc, egui::Button::new("＋"))
            .on_hover_text("文字サイズを大きくする（+1 pt）");
        if inc.clicked() {
            size = size.saturating_add(1).min(FONT_SIZE_MAX);
            size_changed = true;
        }
        inc.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, can_inc, "文字サイズを大きくする")
        });
        egui::ComboBox::from_id_salt(id_salt)
            .width(56.0)
            .selected_text("定番")
            .show_ui(ui, |ui| {
                for &pt in FONT_SIZE_PRESETS {
                    if ui
                        .selectable_label(size == pt, format!("{pt} pt"))
                        .clicked()
                    {
                        size = pt;
                        size_changed = true;
                        explicit_size_set = true;
                    }
                }
            })
            .response
            .widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::ComboBox, true, "定番の文字サイズ")
            });
        if size_changed {
            f.set_u16(fmt_off::SIZE, size);
        }
    });
    (size_changed, explicit_size_set)
}

fn cm_value_props(ui: &mut egui::Ui, doc: &mut Document, i: usize, focus_primary: &mut bool) {
    section(ui, "施工管理値");
    ui.label("施工管理値の表です。表示形式や色・枠線などを設定できます。");
    let raw_layout = cm_value_ref(doc, i).layout;
    let before_layout = cm_value_ref(doc, i).layout_kind();
    let mut chosen_layout = before_layout;
    cm_value_layout_selector(ui, &mut chosen_layout);
    if chosen_layout != before_layout
        && let Some(next) = chosen_layout
    {
        doc.checkpoint(Some(&format!("cm-layout-{i}")));
        cm_value_mut(doc, i).set_layout_kind(next);
    }
    if before_layout.is_none() {
        ui.label(
            RichText::new(format!(
                "現在のファイル値: {raw_layout}（未知の値。変更しない限り保持します）"
            ))
            .small()
            .weak(),
        );
    }

    edit(
        doc,
        &format!("cm-count-{i}"),
        |d| cm_value_ref(d, i).count,
        |d, v| cm_value_mut(d, i).count = v,
        |v| {
            ui.horizontal(|ui| {
                let lbl = ui.label("表示個数");
                let r = ui
                    .add(
                        egui::DragValue::new(v)
                            .range(1..=5)
                            .clamp_existing_to_range(false)
                            .suffix(" 項目"),
                    )
                    .labelled_by(lbl.id);
                if *focus_primary {
                    r.scroll_to_me(Some(egui::Align::Center));
                    r.request_focus();
                    *focus_primary = false;
                }
            });
        },
    );

    let raw_name_style = cm_value_ref(doc, i).name_style;
    let before_name_style = cm_value_ref(doc, i).name_style_kind();
    let mut chosen_name_style = before_name_style;
    ui.label("項目名表示");
    ui.horizontal_wrapped(|ui| {
        for style in tpl::CmValueNameStyle::ALL {
            ui.selectable_value(&mut chosen_name_style, Some(style), style.label());
        }
    });
    if chosen_name_style != before_name_style
        && let Some(next) = chosen_name_style
    {
        doc.checkpoint(Some(&format!("cm-name-style-{i}")));
        cm_value_mut(doc, i).set_name_style_kind(next);
    }
    if before_name_style.is_none() {
        ui.label(
            RichText::new(format!(
                "現在の項目名表示値: {raw_name_style}（未知の値。変更しない限り保持します）"
            ))
            .small()
            .weak(),
        );
    }

    section(ui, "色");
    edit(
        doc,
        &format!("cm-colors-{i}"),
        |d| {
            let c = cm_value_ref(d, i);
            (
                c.design_color,
                c.actual_color,
                tpl::read_fmt_u32(&c.fmt, fmt_off::TEXT_COLOR),
                c.fmt[fmt_off::FILL] != 0,
                tpl::read_fmt_u32(&c.fmt, fmt_off::BG_COLOR),
            )
        },
        |d, (design, actual, text_col, fill, bg)| {
            let c = cm_value_mut(d, i);
            c.design_color = design;
            c.actual_color = actual;
            let mut f = Fmt(&mut c.fmt);
            f.set_u32(fmt_off::TEXT_COLOR, text_col);
            f.set_flag(fmt_off::FILL, fill);
            f.set_u32(fmt_off::BG_COLOR, bg);
        },
        |(design, actual, text_col, fill, bg)| {
            ui.horizontal(|ui| {
                ui.label("設計値");
                color_button(ui, design);
                ui.separator();
                ui.label("実測値");
                color_button(ui, actual);
            });
            ui.horizontal(|ui| {
                ui.label("項目名");
                color_button(ui, text_col);
                ui.separator();
                ui.checkbox(fill, "背景色");
                if color_button(ui, bg) {
                    *fill = true;
                }
            });
        },
    );

    section(ui, "文字の書式");
    edit(
        doc,
        &format!("cm-font-{i}"),
        |d| {
            let c = cm_value_ref(d, i);
            (tpl::fixed_to_string(&c.face), c.fmt)
        },
        |d, (face, fmt)| {
            let c = cm_value_mut(d, i);
            if face != tpl::fixed_to_string(&c.face) {
                c.face = tpl::string_to_fixed(&face);
            }
            c.fmt = fmt;
        },
        |(face, fmt)| {
            let mut f = Fmt(fmt);
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt(("cm-face", i))
                    .width(180.0)
                    .selected_text(face.clone())
                    .show_ui(ui, |ui| {
                        for name in FACES {
                            ui.selectable_value(face, (*name).to_string(), *name);
                        }
                    })
                    .response
                    .widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, "書体"));
            });
            font_size_controls(ui, ("cm-font-size-preset", i), &mut f);
            ui.horizontal(|ui| {
                let mut bold = f.u32(fmt_off::WEIGHT) as i32 > 400;
                if ui
                    .toggle_value(&mut bold, RichText::new(" B ").strong())
                    .on_hover_text("太字")
                    .changed()
                {
                    f.set_u32(fmt_off::WEIGHT, if bold { 700 } else { 400 });
                }
                let mut italic = f.flag(fmt_off::ITALIC);
                if ui
                    .toggle_value(&mut italic, RichText::new(" I ").italics())
                    .on_hover_text("斜体")
                    .changed()
                {
                    f.set_flag(fmt_off::ITALIC, italic);
                }
            });
        },
    );

    section(ui, "枠線");
    edit(
        doc,
        &format!("cm-border-{i}"),
        |d| {
            let c = cm_value_ref(d, i);
            (c.has_border != 0, c.border_color, c.border_weight)
        },
        |d, (has_border, border_color, border_weight)| {
            let c = cm_value_mut(d, i);
            c.has_border = has_border as u32;
            c.border_color = border_color;
            c.border_weight = border_weight;
        },
        |(has_border, border_color, border_weight)| {
            ui.checkbox(has_border, "枠を付ける");
            if *has_border {
                ui.horizontal(|ui| {
                    ui.label("色");
                    color_button(ui, border_color);
                    ui.label("太さ");
                    for (w, t) in [(0u32, "細"), (1, "中"), (2, "太")] {
                        ui.selectable_value(border_weight, w, t);
                    }
                });
            }
        },
    );

    section(ui, "拡張設定");
    edit(
        doc,
        &format!("cm-ext-{i}"),
        |d| {
            let c = cm_value_ref(d, i);
            (c.show_diff(), c.align_center())
        },
        |d, (show_diff, align_center)| {
            let c = cm_value_mut(d, i);
            let prev_show_diff = c.show_diff();
            let prev_align_center = c.align_center();
            if show_diff != prev_show_diff {
                c.set_show_diff(show_diff);
            }
            if align_center != prev_align_center {
                c.set_align_center(align_center);
            }
            d.template.objects[i].tag_version = d.template.objects[i].tag_version.max(2);
        },
        |(show_diff, align_center)| {
            ui.checkbox(show_diff, "差を表示する");
            ui.horizontal(|ui| {
                ui.label("項目文字揃え");
                ui.selectable_value(align_center, false, "左");
                ui.selectable_value(align_center, true, "中央");
            });
        },
    );

    ui.label(
        RichText::new("「横に並べる」「縦に並べる」では、本体側で枠に収まるよう文字サイズが自動調整されることがあります。")
            .small()
            .weak(),
    );
}

fn caption_mut(doc: &mut Document, i: usize) -> &mut tpl::CaptionBody {
    match &mut doc.template.objects[i].body {
        Body::Caption(c) => c,
        _ => unreachable!("文字項目ではありません"),
    }
}

fn caption_ref(doc: &Document, i: usize) -> &tpl::CaptionBody {
    match &doc.template.objects[i].body {
        Body::Caption(c) => c,
        _ => unreachable!("文字項目ではありません"),
    }
}

fn caption_props(
    ui: &mut egui::Ui,
    doc: &mut Document,
    i: usize,
    pictures: u32,
    focus_text: &mut bool,
) {
    section(ui, "内容");
    edit(
        doc,
        &format!("role-{i}"),
        |d| caption_ref(d, i).is_value_cell(),
        |d, v| caption_mut(d, i).is_value = v as i32,
        |v| {
            ui.horizontal(|ui| {
                ui.selectable_value(v, false, "項目名（固定の文字）");
                ui.selectable_value(v, true, "項目値（データを表示）");
            });
        },
    );
    let is_value = caption_ref(doc, i).is_value_cell();
    if !is_value {
        edit(
            doc,
            &format!("text-{i}"),
            |d| caption_ref(d, i).text.to_string_lossy(),
            |d, v| caption_mut(d, i).text = SjisString::from_str(&v),
            |v| {
                let label = ui.label("表示する文字");
                let r = sjis_text_edit(ui, ("text", i), v, |ui, v| {
                    ui.add(
                        egui::TextEdit::multiline(v)
                            .desired_rows(2)
                            .desired_width(f32::INFINITY),
                    )
                    .labelled_by(label.id)
                });
                if *focus_text {
                    r.request_focus();
                    *focus_text = false;
                }
            },
        );
    }
    edit(
        doc,
        &format!("field-{i}"),
        |d| caption_ref(d, i).field.to_string_lossy(),
        |d, v| {
            let c = caption_mut(d, i);
            let prev_field = c.field.to_string_lossy();
            let prev_text = c.text.to_string_lossy();
            c.field = SjisString::from_str(&v);
            c.sync_t108_for_field(is_construction_field(&v));
            if !c.is_value_cell()
                && !v.is_empty()
                && label_text_follows_field(&prev_text, &prev_field)
            {
                c.text = SjisString::from_str(&v);
            }
        },
        |v| {
            ui.horizontal(|ui| {
                let label = ui.label(if is_value {
                    "表示する項目"
                } else {
                    "対応する項目"
                });
                egui::ComboBox::from_id_salt(("field", i))
                    .width(150.0)
                    .selected_text(if v.is_empty() {
                        "（なし）".to_string()
                    } else {
                        v.clone()
                    })
                    .show_ui(ui, |ui| {
                        show_field_combo_items(ui, v, !is_value);
                    })
                    .response
                    .labelled_by(label.id);
            });
            sjis_text_edit(ui, ("field-text", i), v, |ui, v| {
                ui.add(
                    egui::TextEdit::singleline(v)
                        .hint_text("項目名を直接入力")
                        .desired_width(f32::INFINITY),
                )
            });
        },
    );
    if !is_value
        && !caption_ref(doc, i).field.is_empty()
        && caption_ref(doc, i).text != caption_ref(doc, i).field
        && ui.small_button("項目名を表示する文字にする").clicked()
    {
        doc.checkpoint(None);
        let f = caption_ref(doc, i).field.clone();
        caption_mut(doc, i).text = f;
    }
    if caption_ref(doc, i).field.to_string_lossy() == "施工管理値" {
        ui.label(
            RichText::new("※表形式（横・縦）や設計・実測色の設定は、ツールバーの「施工管理値」部品を使ってください。")
                .small()
                .weak(),
        );
    }
    if pictures >= 2 {
        edit(
            doc,
            &format!("link-{i}"),
            |d| d.template.objects[i].link,
            |d, v| d.template.objects[i].link = v,
            |v| {
                ui.horizontal(|ui| {
                    let label = ui.label("どの写真の情報か");
                    egui::ComboBox::from_id_salt(("link", i))
                        .selected_text(if *v == 0 {
                            "指定なし".into()
                        } else {
                            format!("写真 {v}")
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(v, 0, "指定なし");
                            for n in 1..=pictures {
                                ui.selectable_value(v, n, format!("写真 {n}"));
                            }
                        })
                        .response
                        .labelled_by(label.id);
                });
            },
        );
    }

    section(ui, "文字");
    font_props(ui, doc, &[i]);

    section(ui, "枠線");
    edit(
        doc,
        &format!("border-{i}"),
        |d| {
            let c = caption_ref(d, i);
            (c.border != 0, c.border_style)
        },
        |d, (on, style)| {
            let c = caption_mut(d, i);
            c.border = on as i32;
            c.border_style = style;
        },
        |(on, style)| {
            ui.checkbox(on, "枠線を引く");
            if *on {
                match style {
                    Some((col, w)) => {
                        ui.horizontal(|ui| {
                            ui.label("色");
                            color_button(ui, col);
                            ui.label("太さ");
                            for (k, mm) in tpl::BORDER_WIDTHS_MM.iter().enumerate() {
                                ui.selectable_value(w, k as i32, format!("{mm} mm"));
                            }
                        });
                    }
                    None => {
                        ui.label(
                            RichText::new("古い形式のため枠線の色・太さは保存されません。")
                                .small()
                                .weak(),
                        );
                    }
                }
            }
        },
    );
}

/// 文字の書式（複数選択にも使う）。最初の物の値を見せ、変えたら全部に当てる
fn font_props(ui: &mut egui::Ui, doc: &mut Document, idx: &[usize]) {
    let captions: Vec<usize> = idx
        .iter()
        .copied()
        .filter(|&i| matches!(doc.template.objects[i].body, Body::Caption(_)))
        .collect();
    let Some(&first) = captions.first() else {
        ui.label("文字項目が選ばれていません。");
        return;
    };
    let key = format!("font-{captions:?}");
    let before = {
        let c = caption_ref(doc, first);
        (tpl::fixed_to_string(&c.face), c.fmt)
    };
    let (mut face, mut fmt) = before.clone();
    let explicit_size_set;
    {
        let mut f = Fmt(&mut fmt);
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt(("face", first))
                .width(180.0)
                .selected_text(face.clone())
                .show_ui(ui, |ui| {
                    for name in FACES {
                        ui.selectable_value(&mut face, (*name).to_string(), *name);
                    }
                })
                .response
                .widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, "書体"));
        });
        let (_, explicit) = font_size_controls(ui, ("font-size-preset", first), &mut f);
        explicit_size_set = explicit;
        ui.horizontal(|ui| {
            let mut bold = f.u32(fmt_off::WEIGHT) as i32 > 400;
            if ui
                .toggle_value(&mut bold, RichText::new(" B ").strong())
                .on_hover_text("太字")
                .changed()
            {
                f.set_u32(fmt_off::WEIGHT, if bold { 700 } else { 400 });
            }
            for (off, text, tip) in [
                (fmt_off::ITALIC, " I ", "斜体"),
                (fmt_off::UNDERLINE, " U ", "下線"),
                (fmt_off::STRIKE, " S ", "取り消し線"),
            ] {
                let mut v = f.flag(off);
                let rt = match off {
                    fmt_off::ITALIC => RichText::new(text).italics(),
                    fmt_off::UNDERLINE => RichText::new(text).underline(),
                    _ => RichText::new(text).strikethrough(),
                };
                if ui.toggle_value(&mut v, rt).on_hover_text(tip).changed() {
                    f.set_flag(off, v);
                }
            }
            ui.separator();
            let mut vertical = !f.flag(fmt_off::HORIZONTAL);
            if ui.toggle_value(&mut vertical, "縦書き").changed() {
                f.set_flag(fmt_off::HORIZONTAL, !vertical);
            }
        });
        ui.horizontal(|ui| {
            ui.label("行揃え");
            let mut a = f.u8(fmt_off::ALIGN);
            for (v, t) in [(0u8, "左"), (1, "中央"), (2, "右")] {
                if ui.selectable_value(&mut a, v, t).changed() {
                    f.set_u8(fmt_off::ALIGN, a);
                }
            }
            let mut wrap = f.flag(fmt_off::WRAP);
            if ui.checkbox(&mut wrap, "自動折り返し").changed() {
                f.set_flag(fmt_off::WRAP, wrap);
            }
        });
        ui.horizontal(|ui| {
            let mut ls = f.u16(fmt_off::LINE_SPACE);
            if ui
                .add(
                    egui::DragValue::new(&mut ls)
                        .range(0..=300)
                        .prefix("行間 ")
                        .suffix(" %"),
                )
                .changed()
            {
                f.set_u16(fmt_off::LINE_SPACE, ls);
            }
            let mut cs = f.u16(fmt_off::CHAR_SPACE);
            if ui
                .add(
                    egui::DragValue::new(&mut cs)
                        .range(0..=300)
                        .prefix("文字間 ")
                        .suffix(" %"),
                )
                .changed()
            {
                f.set_u16(fmt_off::CHAR_SPACE, cs);
            }
        });
        ui.horizontal(|ui| {
            ui.label("文字色");
            let mut c = f.u32(fmt_off::TEXT_COLOR);
            if color_button(ui, &mut c) {
                f.set_u32(fmt_off::TEXT_COLOR, c);
            }
            ui.separator();
            let mut fill = f.flag(fmt_off::FILL);
            if ui.checkbox(&mut fill, "背景色").changed() {
                f.set_flag(fmt_off::FILL, fill);
            }
            let mut bg = f.u32(fmt_off::BG_COLOR);
            if color_button(ui, &mut bg) {
                f.set_u32(fmt_off::BG_COLOR, bg);
                f.set_flag(fmt_off::FILL, true);
            }
        });
        effect_props(ui, &mut f);
    }
    let target_size = tpl::read_fmt_u16(&fmt, fmt_off::SIZE);
    let size_targets: Vec<usize> = captions
        .iter()
        .copied()
        .filter(|&i| tpl::read_fmt_u16(&caption_ref(doc, i).fmt, fmt_off::SIZE) != target_size)
        .collect();
    let size_differs_in_selection = explicit_size_set && !size_targets.is_empty();
    if (face.clone(), fmt) != before || size_differs_in_selection {
        // 文字の大きさが変わるときは、セルの高さを追従させる。カードの下端に収まらないときは、変更ごと取り消す
        let size = fmt_off::SIZE..fmt_off::SIZE + 2;
        let size_changed = fmt[size.clone()] != before.1[size] || size_differs_in_selection;
        let plan = if size_changed && !size_targets.is_empty() {
            match doc.plan_font_size(&size_targets, target_size) {
                Ok(plan) => Some(plan),
                Err(why) => {
                    doc.notice = Some(why);
                    return;
                }
            }
        } else {
            None
        };
        doc.checkpoint(Some(&key));
        // 変わった項目だけを全員に当てる（ほかの値・未解明のバイトはそれぞれのまま）
        let mut changed: Vec<(usize, usize)> = EDITABLE_FIELDS
            .iter()
            .copied()
            .filter(|&(off, len)| fmt[off..off + len] != before.1[off..off + len])
            .collect();
        if size_differs_in_selection && !changed.contains(&(fmt_off::SIZE, 2)) {
            changed.push((fmt_off::SIZE, 2));
        }
        let face_changed = face != before.0;
        for &i in &captions {
            let c = caption_mut(doc, i);
            for &(off, len) in &changed {
                c.fmt[off..off + len].copy_from_slice(&fmt[off..off + len]);
            }
            if face_changed {
                c.face = tpl::string_to_fixed(&face);
            }
        }
        if let Some(plan) = plan {
            doc.apply_font_size_plan(plan);
        }
    }
}

/// 文字の効果（影付き・袋文字）。選んだ効果に効く値だけを出す
fn effect_props(ui: &mut egui::Ui, f: &mut Fmt) {
    ui.horizontal(|ui| {
        ui.label("効果");
        let mut effect = tpl::TextEffect::from_byte(f.u8(fmt_off::EFFECT));
        for e in tpl::TextEffect::ALL {
            if ui.selectable_value(&mut effect, e, e.label()).changed() {
                f.set_u8(fmt_off::EFFECT, e.byte());
            }
        }
    });
    match tpl::TextEffect::from_byte(f.u8(fmt_off::EFFECT)) {
        tpl::TextEffect::None => {}
        tpl::TextEffect::Shadow => {
            ui.horizontal(|ui| {
                ui.label("影の色");
                let mut c = f.u32(fmt_off::SHADOW_COLOR);
                if color_button(ui, &mut c) {
                    f.set_u32(fmt_off::SHADOW_COLOR, c);
                }
                let mut d = f.u16(fmt_off::SHADOW_DISTANCE);
                if ui
                    .add(
                        egui::DragValue::new(&mut d)
                            .range(0..=60)
                            .clamp_existing_to_range(false)
                            .prefix("距離 "),
                    )
                    .changed()
                {
                    f.set_u16(fmt_off::SHADOW_DISTANCE, d);
                }
                let mut a = f.u32(fmt_off::SHADOW_ANGLE) as i32;
                if ui
                    .add(
                        egui::DragValue::new(&mut a)
                            .range(-180..=360)
                            .clamp_existing_to_range(false)
                            .prefix("向き ")
                            .suffix("°"),
                    )
                    .on_hover_text("右を 0 度として反時計回り（90 = 上、270 = 下）")
                    .changed()
                {
                    f.set_u32(fmt_off::SHADOW_ANGLE, a as u32);
                }
            });
        }
        tpl::TextEffect::Outline => {
            ui.horizontal(|ui| {
                ui.label("縁の色");
                let mut c = f.u32(fmt_off::OUTLINE_COLOR);
                if color_button(ui, &mut c) {
                    f.set_u32(fmt_off::OUTLINE_COLOR, c);
                }
                let mut w = f.u16(fmt_off::OUTLINE_WIDTH);
                if ui
                    .add(
                        egui::DragValue::new(&mut w)
                            .range(0..=60)
                            .clamp_existing_to_range(false)
                            .prefix("太さ "),
                    )
                    .changed()
                {
                    f.set_u16(fmt_off::OUTLINE_WIDTH, w);
                }
            });
        }
    }
}

/// 枠線の設定（複数選択用）。最初の文字項目の値を見せ、変えた項目だけをぜんぶの文字項目に当てる
fn border_props_multi(ui: &mut egui::Ui, doc: &mut Document, idx: &[usize]) {
    let captions: Vec<usize> = idx
        .iter()
        .copied()
        .filter(|&i| matches!(doc.template.objects[i].body, Body::Caption(_)))
        .collect();
    let Some(&first) = captions.first() else {
        return;
    };
    section(ui, "枠線（まとめて変更）");
    let before = {
        let c = caption_ref(doc, first);
        (c.border != 0, c.border_style)
    };
    let mut v = before;
    ui.checkbox(&mut v.0, "枠線を引く");
    if v.0
        && let Some((col, w)) = &mut v.1
    {
        ui.horizontal(|ui| {
            ui.label("色");
            color_button(ui, col);
            ui.label("太さ");
            for (k, mm) in tpl::BORDER_WIDTHS_MM.iter().enumerate() {
                ui.selectable_value(w, k as i32, format!("{mm} mm"));
            }
        });
    }
    if v != before {
        doc.checkpoint(Some(&format!("border-{captions:?}")));
        for &i in &captions {
            let c = caption_mut(doc, i);
            // 枠線の有無・色・太さは、それぞれ変えた方だけを当てる（有無が混ざっていても、太さだけ変えれば有無は保つ）
            if v.0 != before.0 {
                c.border = v.0 as i32;
            }
            // 色・太さは、変えた方だけを当てる。古い形式（色・太さを持たない）の物には足さない
            if let (Some((c0, w0)), Some((c1, w1)), Some((col, w))) =
                (before.1, v.1, c.border_style.as_mut())
            {
                if c1 != c0 {
                    *col = c1;
                }
                if w1 != w0 {
                    *w = w1;
                }
            }
        }
    }
}

/// 選んでいる行の真下に、同じ形の行を足すボタン（表組を 1 行ずつ伸ばす）
fn add_row_button(ui: &mut egui::Ui, doc: &mut Document) {
    section(ui, "表組");
    if ui
        .button("この行の下に行を追加")
        .on_hover_text("同じ幅・高さ・書式の行を真下に足し（重なる下の部品は押し下げます。カードの下端を超えるときは足せません）、項目を標準の並び（工種 → 種別 → 細別 → 写真タイトル → 撮影箇所 → 撮影年月日）で次に進めます（Ctrl+Enter）")
        .clicked()
    {
        doc.add_row_below();
    }
}

fn cm_value_props_multi(ui: &mut egui::Ui, doc: &mut Document, idx: &[usize]) {
    let cms: Vec<usize> = idx
        .iter()
        .copied()
        .filter(|&i| matches!(doc.template.objects[i].body, Body::CmValue(_)))
        .collect();
    let Some(&first) = cms.first() else {
        return;
    };
    section(ui, "施工管理値（まとめて変更）");
    let first_kind = cm_value_ref(doc, first).layout_kind();
    let before = if cms
        .iter()
        .all(|&i| cm_value_ref(doc, i).layout_kind() == first_kind)
    {
        first_kind
    } else {
        None
    };
    let mut chosen = before;
    cm_value_layout_selector(ui, &mut chosen);
    if chosen != before
        && let Some(next) = chosen
    {
        doc.checkpoint(Some(&format!("cm-layout-{cms:?}")));
        for &i in &cms {
            cm_value_mut(doc, i).set_layout_kind(next);
        }
    }
    if before.is_none() {
        ui.label(
            RichText::new("選択中の部品で表示形式が異なるか、未知の値が含まれています。選ぶとまとめて揃えます。")
                .small()
                .weak(),
        );
    }
}

fn multi_props(ui: &mut egui::Ui, doc: &mut Document) {
    let sel: Vec<usize> = doc.selected_editable();
    if sel
        .iter()
        .any(|&i| matches!(doc.template.objects[i].body, Body::Caption(_)))
    {
        section(ui, "文字（まとめて変更）");
        font_props(ui, doc, &sel);
        border_props_multi(ui, doc, &sel);
        add_row_button(ui, doc);
    }
    cm_value_props_multi(ui, doc, &sel);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tpl::{CaptionBody, CmValueBody, Object, PictureBody, Template, default_format};
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    struct State {
        doc: Document,
        focus_text: bool,
    }

    fn caption(text: &str, field: &str, is_value: bool, x: f64) -> Object {
        Object::new(
            Body::Caption(CaptionBody::new(text, field, is_value, 12)),
            [x, 0.5, x + 1.0, 0.8],
        )
    }

    fn picture(x: f64) -> Object {
        Object::new(
            Body::Picture(PictureBody::default()),
            [x, 1.0, x + 1.0, 2.0],
        )
    }

    fn locked() -> Object {
        Object {
            tag_version: 1,
            kind: tpl::KIND_DRAW_OBJECT,
            link: 0,
            rect: [0.0, 0.0, 1.0, 1.0],
            body: Body::Passthrough(vec![0; 22]),
            trailer: None,
        }
    }

    fn cm_value() -> Object {
        let body = CmValueBody {
            text: SjisString::default(),
            c0: 0,
            count: 0,
            design_color: 0,
            actual_color: 0,
            border_color: 0,
            face: tpl::string_to_fixed("ＭＳ Ｐゴシック"),
            fmt: default_format(12),
            layout: 0,
            name_style: 0,
            has_border: 0,
            border_weight: 0,
            x144: 0,
            ext: None,
        };
        Object::new(Body::CmValue(body), [0.0, 3.0, 2.0, 3.5])
    }

    fn harness(objects: Vec<Object>, selection: &[usize]) -> Harness<'static, State> {
        let mut doc = Document::new(
            Template {
                objects,
                ..Template::default()
            },
            "t",
            None,
        );
        doc.selection = selection.iter().copied().collect();
        let mut h = Harness::builder()
            .with_size(egui::vec2(360.0, 900.0))
            .allow_missing_glyphs()
            .with_accessibility_check(true)
            .build_ui_state(
                |ui, s: &mut State| show(ui, &mut s.doc, &mut s.focus_text),
                State {
                    doc,
                    focus_text: false,
                },
            );
        h.run();
        h
    }

    fn caption_body(h: &Harness<'_, State>, i: usize) -> CaptionBody {
        match &h.state().doc.template.objects[i].body {
            Body::Caption(c) => c.clone(),
            other => panic!("文字項目ではありません: {other:?}"),
        }
    }

    fn fmt_of(h: &Harness<'_, State>, i: usize) -> [u8; tpl::FMT_LEN] {
        caption_body(h, i).fmt
    }

    #[test]
    fn card_props_show_layout_and_file_info() {
        let h = harness(vec![locked(), picture(0.1)], &[]);
        h.get_by_label("カード全体");
        h.get_by_label_contains("保存先フォルダ名: TEMP1x3_V");
        h.get_by_label_contains("1 個の図形・部品は本体の形式のまま");
    }

    #[test]
    fn card_props_show_the_card_size_as_the_a4_division() {
        // 1×3 縦は 210 × 99 mm、3×4 縦は 70 × 74.25 mm（表示は 74.2。A4 ÷ 分割数）
        let cases = [
            ((1u16, 3u16), "210.0 × 99.0 mm"),
            ((3, 4), "70.0 × 74.2 mm"),
        ];
        for ((cols, rows), size) in cases {
            let mut h = harness(vec![], &[]);
            h.state_mut().doc.template.header.cols = cols;
            h.state_mut().doc.template.header.rows = rows;
            h.run();
            h.get_by_label_contains(&format!("カードの大きさ: {size}（A4÷分割数）"));
        }
    }

    #[test]
    fn card_layout_can_be_changed_from_presets() {
        let mut h = harness(vec![], &[]);
        h.get_by_label("横1×縦2").click();
        h.run();
        let header = &h.state().doc.template.header;
        assert_eq!(
            (header.cols, header.rows, header.is_portrait()),
            (1, 2, true)
        );
        assert!(h.state().doc.dirty);
        h.get_by_label_contains("保存先フォルダ名: TEMP1x2_V");
        // 向きだけを変えても、分割数は保たれる
        h.get_by_label("横向き").click();
        h.run();
        let header = &h.state().doc.template.header;
        assert_eq!(
            (header.cols, header.rows, header.is_portrait()),
            (1, 2, false)
        );
        h.get_by_label_contains("保存先フォルダ名: TEMP1x2_H");
    }

    #[test]
    fn selection_kind_decides_which_panel_is_shown() {
        let cases: Vec<(Vec<Object>, &str)> = vec![
            (vec![picture(0.1)], "カード内の 1 枚目の写真です"),
            (vec![cm_value()], "施工管理値の表です"),
            (
                vec![locked()],
                "この部品は、本体で作られたままのバイト列を保持",
            ),
            (
                vec![caption("写真タイトル", "写真タイトル", false, 0.1)],
                "表示する文字",
            ),
            (vec![caption("", "写真タイトル", true, 0.1)], "表示する項目"),
        ];
        for (objects, expected) in cases {
            let h = harness(objects, &[0]);
            h.get_by_label_contains(expected);
        }
    }

    #[test]
    fn locked_object_shows_only_the_notice() {
        let h = harness(vec![locked()], &[0]);
        h.get_by_label_contains("保持のみ");
        assert!(
            h.query_by_label_contains("項目値（データを表示）")
                .is_none()
        );
    }

    #[test]
    fn picture_shape_and_border_are_editable_and_keep_other_bits() {
        let mut o = picture(0.1);
        let Body::Picture(p) = &mut o.body else {
            unreachable!()
        };
        p.frame_style = 0x100 | 0x11; // 角丸・細い枠線＋見た目に効かない上位ビット
        let mut h = harness(vec![o], &[0]);
        let style = |h: &Harness<'_, State>| match &h.state().doc.template.objects[0].body {
            Body::Picture(p) => p.frame_style,
            _ => unreachable!(),
        };
        h.get_by_label("楕円").click();
        h.run();
        assert_eq!(style(&h), 0x100 | 0x12);
        h.get_by_label("太い").click();
        h.run();
        assert_eq!(style(&h), 0x100 | 0x32);
        h.get_by_label("四角").click();
        h.run();
        assert_eq!(style(&h), 0x100 | 0x30);
        assert!(h.query_by_label_contains("枠線の色").is_some());
        h.get_by_label("なし").click();
        h.run();
        assert_eq!(style(&h), 0x100);
        assert!(
            h.query_by_label_contains("枠線の色").is_none(),
            "太さが「なし」のときは色を出さない"
        );
    }

    #[test]
    fn picture_border_color_is_kept_when_switching_width() {
        let mut o = picture(0.1);
        let Body::Picture(p) = &mut o.body else {
            unreachable!()
        };
        p.border_color = 0x4080ff;
        let mut h = harness(vec![o], &[0]);
        h.get_by_label("中").click();
        h.run();
        let Body::Picture(p) = &h.state().doc.template.objects[0].body else {
            unreachable!()
        };
        assert_eq!(
            (p.border(), p.border_color),
            (tpl::PictureBorder::Medium, 0x4080ff)
        );
    }
    #[test]
    fn default_face_is_offered_in_the_font_list() {
        assert!(FACES.contains(&tpl::DEFAULT_FACE));
        // 游ゴシック・游明朝も選べる（どちらもこのアプリは画面でそのまま描ける）
        assert!(FACES.contains(&"游ゴシック") && FACES.contains(&"游明朝"));
    }

    #[test]
    fn picture_number_counts_from_first_picture() {
        let h = harness(vec![picture(0.1), picture(2.0)], &[1]);
        h.get_by_label_contains("カード内の 2 枚目の写真です");
    }

    #[test]
    fn role_switch_is_one_undo_step() {
        let mut h = harness(vec![caption("見出し", "写真タイトル", false, 0.1)], &[0]);
        h.get_by_label("項目値（データを表示）").click();
        h.run();
        assert_eq!(caption_body(&h, 0).is_value, 1);
        h.state_mut().doc.undo();
        assert_eq!(caption_body(&h, 0).is_value, 0);
    }

    #[test]
    fn empty_label_can_take_field_name() {
        let mut h = harness(vec![caption("", "工種", false, 0.1)], &[0]);
        h.get_by_label("項目名を表示する文字にする").click();
        h.run();
        assert_eq!(caption_body(&h, 0).text.to_string_lossy(), "工種");
        assert!(h.query_by_label("項目名を表示する文字にする").is_none());
    }

    #[test]
    fn link_selector_appears_only_with_two_pictures() {
        let cases = [(1usize, false), (2, true)];
        for (pictures, shown) in cases {
            let mut objects: Vec<Object> = (0..pictures).map(|k| picture(k as f64 * 2.0)).collect();
            objects.push(caption("a", "", false, 0.1));
            let sel = objects.len() - 1;
            let h = harness(objects, &[sel]);
            assert_eq!(
                h.query_by_label_contains("どの写真の情報か").is_some(),
                shown,
                "{pictures} 枚"
            );
        }
    }

    #[test]
    fn add_row_button_adds_the_whole_row_below_the_selected_caption() {
        let label = Object::new(
            Body::Caption(CaptionBody::new("工種", "工種", false, 12)),
            [0.1, 0.5, 0.6, 0.75],
        );
        let value = Object::new(
            Body::Caption(CaptionBody::new("", "工種", true, 12)),
            [0.6, 0.5, 2.0, 0.75],
        );
        let mut h = harness(vec![label, value], &[0]);
        h.get_by_label("この行の下に行を追加").click();
        h.run();
        assert_eq!(h.state().doc.template.objects.len(), 4);
        assert_eq!(caption_body(&h, 2).field.to_string_lossy(), "種別");
        assert_eq!(caption_body(&h, 3).field.to_string_lossy(), "種別");
        // 複数選択のパネルにもある
        let mut h = harness(
            vec![caption("a", "", false, 0.1), caption("b", "", false, 2.0)],
            &[0, 1],
        );
        h.get_by_label("この行の下に行を追加").click();
        h.run();
        assert_eq!(h.state().doc.template.objects.len(), 4);
    }

    #[test]
    fn multi_selection_border_applies_only_the_changed_part() {
        let mut a = CaptionBody::new("a", "", false, 12);
        a.border_style = Some((0, 0));
        let mut b = CaptionBody::new("b", "", false, 12);
        b.border_style = Some((0x00ff, 1));
        let mut legacy = CaptionBody::new("c", "", false, 12);
        legacy.border_style = None;
        let objs = [a, b, legacy]
            .into_iter()
            .enumerate()
            .map(|(k, c)| Object::new(Body::Caption(c), [k as f64, 0.5, k as f64 + 0.9, 0.8]))
            .collect();
        let mut h = harness(objs, &[0, 1, 2]);
        // 太さだけを変えると、色はそれぞれのまま。古い形式の物には、色・太さは足されない
        h.get_by_label("0.7 mm").click();
        h.run();
        assert_eq!(caption_body(&h, 0).border_style, Some((0, 2)));
        assert_eq!(caption_body(&h, 1).border_style, Some((0x00ff, 2)));
        assert_eq!(caption_body(&h, 2).border_style, None);
        // 枠線を引くを切ると、ぜんぶ切れる
        h.get_by_label("枠線を引く").click();
        h.run();
        for i in 0..3 {
            assert_eq!(caption_body(&h, i).border, 0, "#{i}");
        }
    }

    #[test]
    fn multi_selection_border_keeps_a_mixed_on_off_state_when_only_the_width_changes() {
        let mut on = CaptionBody::new("a", "", false, 12);
        on.border = 1;
        on.border_style = Some((0, 0));
        let mut off = CaptionBody::new("b", "", false, 12);
        off.border = 0;
        off.border_style = Some((0, 0));
        let objs = [on, off]
            .into_iter()
            .enumerate()
            .map(|(k, c)| Object::new(Body::Caption(c), [k as f64, 0.5, k as f64 + 0.9, 0.8]))
            .collect();
        // 先頭は枠線あり、2 つ目は枠線なし。太さだけを変えても、2 つ目に枠線は付かない
        let mut h = harness(objs, &[0, 1]);
        h.get_by_label("0.7 mm").click();
        h.run();
        assert_eq!(caption_body(&h, 0).border, 1);
        assert_eq!(caption_body(&h, 0).border_style, Some((0, 2)));
        assert_eq!(caption_body(&h, 1).border, 0);
        assert_eq!(caption_body(&h, 1).border_style, Some((0, 2)));
        // 有無を変えたときは、ぜんぶに当たる
        h.get_by_label("枠線を引く").click();
        h.run();
        assert_eq!(caption_body(&h, 0).border, 0);
        assert_eq!(caption_body(&h, 1).border, 0);
        h.get_by_label("枠線を引く").click();
        h.run();
        assert_eq!(caption_body(&h, 0).border, 1);
        assert_eq!(caption_body(&h, 1).border, 1);
    }
    #[test]
    fn border_toggle_and_width_edit_caption() {
        let mut h = harness(vec![caption("a", "", false, 0.1)], &[0]);
        h.get_by_label("0.7 mm").click();
        h.run();
        assert_eq!(caption_body(&h, 0).border_style, Some((0, 2)));
        h.get_by_label("枠線を引く").click();
        h.run();
        assert_eq!(caption_body(&h, 0).border, 0);
        assert!(h.query_by_label("0.7 mm").is_none());
    }

    #[test]
    fn legacy_caption_has_no_border_style_controls() {
        let mut c = CaptionBody::new("a", "", false, 12);
        c.border_style = None;
        let h = harness(
            vec![Object::new(Body::Caption(c), [0.1, 0.5, 1.1, 0.8])],
            &[0],
        );
        h.get_by_label_contains("古い形式のため枠線の色・太さは保存されません");
    }

    #[test]
    fn font_toggles_change_only_their_own_byte() {
        let cases: Vec<(&str, usize, u8)> = vec![
            (" I ", fmt_off::ITALIC, 1),
            (" U ", fmt_off::UNDERLINE, 1),
            (" S ", fmt_off::STRIKE, 1),
        ];
        for (label, off, expected) in cases {
            let mut h = harness(vec![caption("a", "", false, 0.1)], &[0]);
            let before = fmt_of(&h, 0);
            h.get_by_label(label).click();
            h.run();
            let after = fmt_of(&h, 0);
            assert_eq!(after[off], expected, "{label}");
            for k in (0..tpl::FMT_LEN).filter(|&k| k != off) {
                assert_eq!(after[k], before[k], "{label}: byte {k:#x}");
            }
        }
    }

    #[test]
    fn bold_vertical_wrap_and_alignment() {
        let mut h = harness(vec![caption("a", "", false, 0.1)], &[0]);
        h.get_by_label(" B ").click();
        h.run();
        assert_eq!(tpl::read_fmt(&fmt_of(&h, 0), fmt_off::WEIGHT), 700);
        h.get_by_label(" B ").click();
        h.run();
        assert_eq!(tpl::read_fmt(&fmt_of(&h, 0), fmt_off::WEIGHT), 400);
        h.get_by_label("縦書き").click();
        h.run();
        assert_eq!(fmt_of(&h, 0)[fmt_off::HORIZONTAL], 0);
        h.get_by_label("中央").click();
        h.run();
        assert_eq!(fmt_of(&h, 0)[fmt_off::ALIGN], 1);
        // 既定値は自動折り返しあり
        assert_eq!(fmt_of(&h, 0)[fmt_off::WRAP], 1);
        h.get_by_label("自動折り返し").click();
        h.run();
        assert_eq!(fmt_of(&h, 0)[fmt_off::WRAP], 0);
    }

    #[test]
    fn background_checkbox_sets_fill_flag() {
        let mut h = harness(vec![caption("a", "", false, 0.1)], &[0]);
        assert_eq!(fmt_of(&h, 0)[fmt_off::FILL], 0);
        h.get_by_label("背景色").click();
        h.run();
        assert_eq!(fmt_of(&h, 0)[fmt_off::FILL], 1);
    }

    #[test]
    fn effect_buttons_change_only_the_effect_byte_and_show_matching_controls() {
        let mut h = harness(vec![caption("a", "", false, 0.1)], &[0]);
        let before = fmt_of(&h, 0);
        assert!(h.query_by_label("影の色").is_none());
        assert!(h.query_by_label("縁の色").is_none());

        h.get_by_label("影付き").click();
        h.run();
        let shadow = fmt_of(&h, 0);
        assert_eq!(shadow[fmt_off::EFFECT], 1);
        assert!(h.query_by_label("影の色").is_some());
        assert!(h.query_by_label("縁の色").is_none());

        h.get_by_label("袋文字").click();
        h.run();
        assert_eq!(fmt_of(&h, 0)[fmt_off::EFFECT], 2);
        assert!(h.query_by_label("縁の色").is_some());
        assert!(h.query_by_label("影の色").is_none());

        h.get_by_label("なし").click();
        h.run();
        // 効果を戻せば、ほかのバイトを含めて元どおり
        assert_eq!(fmt_of(&h, 0), before);
    }

    #[test]
    fn effect_values_are_kept_when_the_effect_is_untouched() {
        // 実物には 0x04 が 3〜7 のものもある。触らない限り、効果欄を出しても書き換えない
        let mut c = CaptionBody::new("a", "", false, 12);
        c.fmt[fmt_off::EFFECT] = 5;
        let o = Object::new(Body::Caption(c), [0.1, 0.1, 1.0, 0.4]);
        let mut h = harness(vec![o], &[0]);
        h.run();
        assert_eq!(fmt_of(&h, 0)[fmt_off::EFFECT], 5);
    }

    #[test]
    fn out_of_range_effect_values_are_not_rewritten_by_just_showing_them() {
        // 実物に範囲外の距離・太さ・向きがあっても、表示するだけで書き換えない（複数選択で他へ伝播もしない）
        let make = |effect: u8, dist: u16, width: u16, angle: i32| {
            let mut c = CaptionBody::new("a", "", false, 12);
            c.fmt[fmt_off::EFFECT] = effect;
            c.fmt[fmt_off::SHADOW_DISTANCE..fmt_off::SHADOW_DISTANCE + 2]
                .copy_from_slice(&dist.to_le_bytes());
            c.fmt[fmt_off::OUTLINE_WIDTH..fmt_off::OUTLINE_WIDTH + 2]
                .copy_from_slice(&width.to_le_bytes());
            c.fmt[fmt_off::SHADOW_ANGLE..fmt_off::SHADOW_ANGLE + 4]
                .copy_from_slice(&angle.to_le_bytes());
            Object::new(Body::Caption(c), [0.1, 0.1, 1.0, 0.4])
        };
        let cases: Vec<(&str, Vec<Object>, Vec<usize>)> = vec![
            ("影・単独", vec![make(1, 90, 90, -270)], vec![0]),
            ("袋文字・単独", vec![make(2, 90, 90, -270)], vec![0]),
            (
                "複数選択",
                vec![make(1, 90, 3, -270), make(1, 7, 3, -45)],
                vec![0, 1],
            ),
            (
                "袋文字・複数選択",
                vec![make(2, 1, 90, 0), make(2, 1, 5, 0)],
                vec![0, 1],
            ),
        ];
        for (name, objects, selection) in cases {
            // harness() は作った直後に 1 フレーム描くので、前の値は描く前の部品から取る
            let before: Vec<[u8; tpl::FMT_LEN]> = objects
                .iter()
                .map(|o| match &o.body {
                    Body::Caption(c) => c.fmt,
                    _ => unreachable!(),
                })
                .collect();
            let mut h = harness(objects, &selection);
            h.run();
            for (i, b) in before.iter().enumerate() {
                assert_eq!(&fmt_of(&h, i), b, "{name}: #{i}");
            }
        }
    }

    #[test]
    fn font_face_can_be_switched() {
        let mut h = harness(vec![caption("a", "", false, 0.1)], &[0]);
        h.get_by_label("書体").click();
        h.run();
        h.get_by_label("ＭＳ 明朝").click();
        h.run();
        assert_eq!(tpl::fixed_to_string(&caption_body(&h, 0).face), "ＭＳ 明朝");
    }

    #[test]
    fn multi_selection_applies_only_changed_fields_to_every_caption() {
        let mut a = CaptionBody::new("a", "", false, 10);
        let mut b = CaptionBody::new("b", "", false, 18);
        // 画面で触れない未解明のバイトは、それぞれの値のまま残る
        a.fmt[0x0c] = 0x11;
        b.fmt[0x0c] = 0x22;
        let mut h = harness(
            vec![
                Object::new(Body::Caption(a), [0.1, 0.5, 1.1, 0.8]),
                Object::new(Body::Caption(b), [1.2, 0.5, 2.2, 0.8]),
                picture(3.0),
            ],
            &[0, 1, 2],
        );
        h.get_by_label_contains("3 個を選択中");
        h.get_by_label(" B ").click();
        h.run();
        for (i, size, unknown) in [(0usize, 10u16, 0x11u8), (1, 18, 0x22)] {
            let f = fmt_of(&h, i);
            assert_eq!(tpl::read_fmt(&f, fmt_off::WEIGHT), 700, "#{i}");
            assert_eq!(tpl::read_fmt_u16(&f, fmt_off::SIZE), size, "#{i}");
            assert_eq!(f[0x0c], unknown, "#{i}");
        }
    }

    #[test]
    fn multi_selection_without_captions_has_no_font_section() {
        let h = harness(vec![picture(0.1), picture(2.0)], &[0, 1]);
        h.get_by_label_contains("2 個を選択中");
        assert!(h.query_by_label_contains("文字（まとめて変更）").is_none());
    }

    #[test]
    fn geometry_edit_updates_rect() {
        let mut h = harness(vec![caption("a", "", false, 0.1)], &[0]);
        h.get_by_label_contains("幅").set_value_accesskit(40.0);
        h.run();
        let r = h.state().doc.template.objects[0].normalized();
        assert!(((r[2] - r[0]) * MM_PER_INCH - 40.0).abs() < 0.2, "{r:?}");
        assert!(h.state().doc.dirty);
    }

    #[test]
    fn unmappable_text_is_rejected_with_a_warning() {
        // cp932 に無い文字（絵文字など）は入力を受け付けず、警告を出す。別の文字列へ化けて保存されない
        let mut object = caption("a", "", false, 0.1);
        if let Body::Caption(c) = &mut object.body {
            c.text = SjisString::from_str("あ");
        }
        let mut h = harness(vec![object], &[0]);
        assert!(h.query_by_label_contains("本体で扱えない文字").is_none());
        h.get_by_role(egui::accesskit::Role::MultilineTextInput)
            .focus();
        h.get_by_role(egui::accesskit::Role::MultilineTextInput)
            .type_text("😀");
        h.run();
        assert_eq!(caption_body(&h, 0).text.to_string_lossy(), "あ");
        assert!(h.query_by_label_contains("本体で扱えない文字").is_some());
        // 表せる文字はそのまま入り、警告は消える
        h.get_by_role(egui::accesskit::Role::MultilineTextInput)
            .type_text("い");
        h.run();
        assert_eq!(caption_body(&h, 0).text.to_string_lossy(), "あい");
        assert!(h.query_by_label_contains("本体で扱えない文字").is_none());
    }

    #[test]
    fn draft_properties_choose_which_drawing_to_show() {
        let draft = Object::new(Body::Draft(tpl::DraftBody::default()), [0.5, 0.5, 2.5, 1.5]);
        let mut h = harness(vec![draft], &[0]);
        h.get_by_label_contains("工事全体の参考図");
        h.get_all_by_role(egui::accesskit::Role::SpinButton)
            .find(|n| n.value().is_some_and(|v| v.contains("1 枚目")))
            .expect("表示する参考図の欄")
            .click();
        h.run();
        // 編集中の欄（値は単位なしの「1」）に書き込む
        h.get_all_by_role(egui::accesskit::Role::SpinButton)
            .find(|n| n.value().as_deref() == Some("1"))
            .expect("編集中の欄")
            .type_text("3");
        h.key_press(egui::Key::Enter);
        h.run();
        assert_eq!(draft_ref(&h.state().doc, 0).index, 2);
        // 「元に戻す」1 回で戻る
        h.state_mut().doc.undo();
        assert_eq!(draft_ref(&h.state().doc, 0).index, 0);
    }

    /// 文字サイズの欄に、値を入れる（クリックして、書き換えて、Enter）
    fn set_font_size(h: &mut Harness<'_, State>, pt: u16) {
        let now = tpl::read_fmt_u16(&fmt_of(h, 0), fmt_off::SIZE);
        let spin = h
            .get_all_by_role(egui::accesskit::Role::SpinButton)
            .find(|n| n.value().is_some_and(|v| v.contains(&format!("{now} pt"))))
            .expect("文字サイズの欄");
        spin.click();
        h.run();
        h.get_by_role(egui::accesskit::Role::TextInput)
            .type_text(&pt.to_string());
        h.key_press(egui::Key::Enter);
        h.run();
    }

    #[test]
    fn changing_the_font_size_in_the_panel_makes_the_cell_height_follow() {
        // 項目名（0）と値（1）の行（高さ 0.3 in）。その下に、直下の部品（2）
        let mut a = caption("名", "", false, 0.1);
        a.rect = [0.1, 0.5, 1.1, 0.8];
        let mut b = caption("", "工種", true, 1.1);
        b.rect = [1.1, 0.5, 2.1, 0.8];
        let mut c = caption("下", "", false, 0.1);
        c.rect = [0.1, 0.8, 2.1, 1.0];
        let mut h = harness(vec![a, b, c], &[0]);
        set_font_size(&mut h, 24);
        let need = (24.0 * 1.1 + 3.0) / 72.0;
        let rect =
            |h: &Harness<'_, State>, i: usize| h.state().doc.template.objects[i].normalized();
        assert_eq!(tpl::read_fmt_u16(&fmt_of(&h, 0), fmt_off::SIZE), 24);
        assert!((rect(&h, 0)[3] - (0.5 + need)).abs() < 1e-9, "項目名の高さ");
        assert!(
            (rect(&h, 1)[3] - (0.5 + need)).abs() < 1e-9,
            "同じ行の値も同じ高さ"
        );
        assert!(
            (rect(&h, 2)[1] - (0.5 + need)).abs() < 1e-9,
            "下の部品が押し下げられる"
        );
        // 元に戻す 1 回で、大きさも高さも押し下げも戻る
        h.state_mut().doc.undo();
        assert_eq!(tpl::read_fmt_u16(&fmt_of(&h, 0), fmt_off::SIZE), 12);
        assert_eq!(rect(&h, 0), [0.1, 0.5, 1.1, 0.8]);
        assert_eq!(rect(&h, 2), [0.1, 0.8, 2.1, 1.0]);
    }

    #[test]
    fn changing_the_font_size_is_refused_when_the_card_bottom_would_be_exceeded() {
        let card_h = crate::layout::a4_division(&Template::default().header).1;
        let mut a = caption("名", "", false, 0.1);
        a.rect = [0.1, card_h - 0.3, 1.1, card_h];
        let mut h = harness(vec![a], &[0]);
        set_font_size(&mut h, 24);
        // 大きさも高さも変えず、理由を伝え、「元に戻す」の履歴も積まない
        assert_eq!(tpl::read_fmt_u16(&fmt_of(&h, 0), fmt_off::SIZE), 12);
        assert_eq!(
            h.state().doc.template.objects[0].rect,
            [0.1, card_h - 0.3, 1.1, card_h]
        );
        let why = h.state().doc.notice.clone().expect("理由");
        assert!(why.contains("カードの下端に収まらない"), "{why}");
        assert!(!h.state().doc.can_undo());
    }

    #[test]
    fn picking_a_palette_color_changes_the_caption_color_and_is_remembered() {
        let mut h = harness(vec![caption("名", "", false, 0.1)], &[0]);
        // 文字色のボタン（初期は黒）を押すと、パレット（テーマの色・標準の色）が開く
        h.get_all_by_label("色 #000000")
            .next()
            .expect("文字色")
            .click();
        h.run();
        h.get_by_label("テーマの色");
        h.get_by_label("標準の色");
        // 標準の赤を選ぶと、文字色が変わり、パレットが閉じ、最近使った色に入る
        h.get_by_label("色 #FF0000").click();
        h.run();
        assert_eq!(
            tpl::read_fmt(&fmt_of(&h, 0), fmt_off::TEXT_COLOR),
            tpl::rgb_colorref([0xff, 0x00, 0x00])
        );
        assert!(h.query_by_label("テーマの色").is_none(), "選んだら閉じる");
        assert_eq!(crate::palette::recent(&h.ctx), vec![[0xff, 0x00, 0x00]]);
        // もう一度開くと、「最近使った色」に出る。別の色を選ぶと、新しい順に並ぶ
        h.get_all_by_label("色 #FF0000")
            .next()
            .expect("文字色")
            .click();
        h.run();
        h.get_by_label("最近使った色");
        h.get_by_label("色 #00B050").click();
        h.run();
        assert_eq!(
            crate::palette::recent(&h.ctx),
            vec![[0x00, 0xb0, 0x50], [0xff, 0x00, 0x00]]
        );
    }

    #[test]
    fn unmappable_field_name_is_rejected_too() {
        let mut h = harness(vec![caption("a", "写真タイトル", true, 0.1)], &[0]);
        let input = h.get_by_role(egui::accesskit::Role::TextInput);
        input.focus();
        h.get_by_role(egui::accesskit::Role::TextInput)
            .type_text("😀");
        h.run();
        assert_eq!(caption_body(&h, 0).field.to_string_lossy(), "写真タイトル");
        assert!(h.query_by_label_contains("本体で扱えない文字").is_some());
    }
    #[test]
    fn focus_request_is_consumed_by_the_text_field() {
        let mut h = harness(vec![caption("a", "", false, 0.1)], &[0]);
        h.state_mut().focus_text = true;
        h.run();
        assert!(!h.state().focus_text);
    }

    fn cm_value_with(layout: u32, x: f64) -> Object {
        let mut obj = cm_value();
        obj.tag_version = 2;
        obj.rect = [x, 3.0, x + 2.0, 3.5];
        if let Body::CmValue(c) = &mut obj.body {
            c.c0 = 7;
            c.count = 3;
            c.design_color = 0x00ff_0000;
            c.actual_color = 0x0000_00ff;
            c.border_color = 0x0011_2233;
            c.layout = layout;
            c.name_style = 2;
            c.has_border = 1;
            c.border_weight = 1;
            c.x144 = 9;
            c.ext = Some((1, 1, vec![[0x5a; 68]]));
        }
        obj
    }

    fn cm_value_body(h: &Harness<'_, State>, i: usize) -> CmValueBody {
        match &h.state().doc.template.objects[i].body {
            Body::CmValue(c) => c.clone(),
            other => panic!("施工管理値ではありません: {other:?}"),
        }
    }

    #[test]
    fn cm_value_layout_can_be_changed_and_undone_while_preserving_other_fields() {
        let mut h = harness(vec![cm_value_with(0, 0.0)], &[0]);
        let before = cm_value_body(&h, 0);

        h.get_by_label("横に並べる").click();
        h.run();
        let after_h = cm_value_body(&h, 0);
        assert_eq!(after_h.layout, 1);
        let mut expected = before.clone();
        expected.layout = 1;
        assert_eq!(after_h, expected, "表示形式以外の項目は不変");

        // 同じ操作キーなので連続切替でも Undo 1 回で元に戻る
        h.get_by_label("縦に並べる").click();
        h.run();
        assert_eq!(cm_value_body(&h, 0).layout, 2);

        h.state_mut().doc.undo();
        assert_eq!(cm_value_body(&h, 0), before);
    }

    #[test]
    fn cm_value_unknown_layout_is_preserved_until_changed() {
        let mut h = harness(vec![cm_value_with(99, 0.0)], &[0]);
        h.run();
        assert_eq!(
            cm_value_body(&h, 0).layout,
            99,
            "開いただけでは未知の値を書き換えない"
        );
        assert!(!h.state().doc.dirty);
        h.get_by_label_contains("現在のファイル値: 99");

        h.get_by_label("項目ごとに表示").click();
        h.run();
        assert_eq!(cm_value_body(&h, 0).layout, 0);
        assert!(h.state().doc.dirty);
    }

    #[test]
    fn multi_selection_updates_all_cm_values_in_one_undo() {
        let objects = vec![
            cm_value_with(0, 0.0),
            caption("工種", "工種", false, 0.0),
            cm_value_with(2, 2.2),
        ];
        let mut h = harness(objects, &[0, 1, 2]);
        h.get_by_label("施工管理値（まとめて変更）");
        h.get_by_label_contains("表示形式が異なる");

        h.get_by_label("横に並べる").click();
        h.run();
        assert_eq!(cm_value_body(&h, 0).layout, 1);
        assert_eq!(cm_value_body(&h, 2).layout, 1);
        assert!(h.query_by_label_contains("表示形式が異なる").is_none());

        h.state_mut().doc.undo();
        assert_eq!(cm_value_body(&h, 0).layout, 0);
        assert_eq!(cm_value_body(&h, 2).layout, 2);
    }

    #[test]
    fn saving_breaks_cm_value_layout_undo_coalesce_for_single_and_multi_selection() {
        let tmp = crate::test_support::TempDir::new("cm-layout-save-undo");

        // 単一選択: 0 -> 1 -> 保存 -> 2 -> Undo 1 回で保存した 1 に戻る
        let mut h = harness(vec![cm_value_with(0, 0.0)], &[0]);
        h.get_by_label("横に並べる").click();
        h.run();
        assert_eq!(cm_value_body(&h, 0).layout, 1);
        h.state_mut()
            .doc
            .save_to(&tmp.path().join("single.TPL"))
            .expect("save single");
        h.get_by_label("縦に並べる").click();
        h.run();
        assert_eq!(cm_value_body(&h, 0).layout, 2);
        h.state_mut().doc.undo();
        assert_eq!(cm_value_body(&h, 0).layout, 1);
        h.state_mut().doc.undo();
        assert_eq!(cm_value_body(&h, 0).layout, 0);

        // 複数選択: [0, 2] -> [1, 1] -> 保存 -> [2, 2] -> Undo 1 回で保存した [1, 1] に戻る
        let objects = vec![cm_value_with(0, 0.0), cm_value_with(2, 2.2)];
        let mut h = harness(objects, &[0, 1]);
        h.get_by_label("横に並べる").click();
        h.run();
        assert_eq!(
            (cm_value_body(&h, 0).layout, cm_value_body(&h, 1).layout),
            (1, 1)
        );
        h.state_mut()
            .doc
            .save_to(&tmp.path().join("multi.TPL"))
            .expect("save multi");
        h.get_by_label("縦に並べる").click();
        h.run();
        assert_eq!(
            (cm_value_body(&h, 0).layout, cm_value_body(&h, 1).layout),
            (2, 2)
        );
        h.state_mut().doc.undo();
        assert_eq!(
            (cm_value_body(&h, 0).layout, cm_value_body(&h, 1).layout),
            (1, 1)
        );
        h.state_mut().doc.undo();
        assert_eq!(
            (cm_value_body(&h, 0).layout, cm_value_body(&h, 1).layout),
            (0, 2)
        );
    }

    #[test]
    fn font_size_step_buttons_coalesce_undo_and_update_cell_height() {
        let mut obj = caption("工種", "工種", false, 0.2);
        obj.rect = [0.2, 0.5, 1.2, 0.5 + (12.0 * 1.1 + 3.0) / 72.0];
        let mut h = harness(vec![obj], &[0]);
        let initial_size = tpl::read_fmt_u16(&caption_ref(&h.state().doc, 0).fmt, fmt_off::SIZE);
        let initial_h =
            h.state().doc.template.objects[0].rect[3] - h.state().doc.template.objects[0].rect[1];

        h.get_by_label("文字サイズを大きくする").click();
        h.run();
        h.get_by_label("文字サイズを大きくする").click();
        h.run();
        assert_eq!(
            tpl::read_fmt_u16(&caption_ref(&h.state().doc, 0).fmt, fmt_off::SIZE),
            initial_size + 2
        );
        let grown_h =
            h.state().doc.template.objects[0].rect[3] - h.state().doc.template.objects[0].rect[1];
        assert!(grown_h > initial_h);

        h.get_by_label("文字サイズを小さくする").click();
        h.run();
        assert_eq!(
            tpl::read_fmt_u16(&caption_ref(&h.state().doc, 0).fmt, fmt_off::SIZE),
            initial_size + 1
        );

        // 連続した増減操作は 1 回の Undo で元の大きさと高さに戻る
        h.state_mut().doc.undo();
        assert_eq!(
            tpl::read_fmt_u16(&caption_ref(&h.state().doc, 0).fmt, fmt_off::SIZE),
            initial_size
        );
        let restored_h =
            h.state().doc.template.objects[0].rect[3] - h.state().doc.template.objects[0].rect[1];
        assert!((restored_h - initial_h).abs() < 1e-9);
    }

    #[test]
    fn font_size_preset_dropdown_sets_selected_size() {
        let mut h = harness(vec![caption("工種", "工種", false, 0.2)], &[0]);
        h.get_by_label("定番の文字サイズ").click();
        h.run();
        h.get_by_label("8 pt").click();
        h.run();
        assert_eq!(
            tpl::read_fmt_u16(&caption_ref(&h.state().doc, 0).fmt, fmt_off::SIZE),
            8
        );
    }

    #[test]
    fn font_size_preset_applies_to_multi_selection_even_when_matching_first() {
        let mut first = caption("工種", "工種", false, 0.2);
        first.rect = [0.2, 0.2, 1.2, 0.2 + (12.0 * 1.1 + 3.0) / 72.0];
        let mut second = caption("種別", "種別", false, 0.2);
        if let Body::Caption(c) = &mut second.body {
            Fmt(&mut c.fmt).set_u16(fmt_off::SIZE, 18);
        }
        let second_initial_h = (18.0 * 1.1 + 3.0) / 72.0;
        second.rect = [0.2, 0.8, 1.2, 0.8 + second_initial_h];

        let mut h = harness(vec![first, second], &[0, 1]);
        h.get_by_label("定番の文字サイズ").click();
        h.run();
        h.get_by_label("12 pt").click();
        h.run();

        assert_eq!(
            tpl::read_fmt_u16(&caption_ref(&h.state().doc, 0).fmt, fmt_off::SIZE),
            12
        );
        assert_eq!(
            tpl::read_fmt_u16(&caption_ref(&h.state().doc, 1).fmt, fmt_off::SIZE),
            12
        );
        let second_after_h =
            h.state().doc.template.objects[1].rect[3] - h.state().doc.template.objects[1].rect[1];
        assert!(second_after_h < second_initial_h);

        h.state_mut().doc.undo();
        assert_eq!(
            tpl::read_fmt_u16(&caption_ref(&h.state().doc, 0).fmt, fmt_off::SIZE),
            12
        );
        assert_eq!(
            tpl::read_fmt_u16(&caption_ref(&h.state().doc, 1).fmt, fmt_off::SIZE),
            18
        );
        let second_restored_h =
            h.state().doc.template.objects[1].rect[3] - h.state().doc.template.objects[1].rect[1];
        assert!((second_restored_h - second_initial_h).abs() < 1e-9);
    }

    #[test]
    fn font_size_preset_skips_unchanged_row_near_bottom_when_shrinking_other_row() {
        let card_h = card_frame(&tpl::Template::default()).height;
        // 先頭は 12 pt のままカード下端ぎりぎりに高さ 0.11 in で配置（変更不要な別行）
        let mut bottom_unchanged = caption("工種", "工種", false, 0.2);
        let bottom_rect = [0.2, card_h - 0.12, 1.2, card_h - 0.01];
        bottom_unchanged.rect = bottom_rect;

        // 別行の 18 pt 項目を定番の 12 pt に縮小する
        let mut upper_18pt = caption("種別", "種別", false, 0.2);
        if let Body::Caption(c) = &mut upper_18pt.body {
            Fmt(&mut c.fmt).set_u16(fmt_off::SIZE, 18);
        }
        let upper_initial_h = (18.0 * 1.1 + 3.0) / 72.0;
        upper_18pt.rect = [0.2, 0.2, 1.2, 0.2 + upper_initial_h];

        let mut h = harness(vec![bottom_unchanged, upper_18pt], &[0, 1]);
        h.get_by_label("定番の文字サイズ").click();
        h.run();
        h.get_by_label("12 pt").click();
        h.run();

        assert!(h.state().doc.notice.is_none());
        assert_eq!(
            tpl::read_fmt_u16(&caption_ref(&h.state().doc, 0).fmt, fmt_off::SIZE),
            12
        );
        assert_eq!(
            tpl::read_fmt_u16(&caption_ref(&h.state().doc, 1).fmt, fmt_off::SIZE),
            12
        );
        // 下端の未変更行は高さを広げられずそのまま保たれる
        assert_eq!(h.state().doc.template.objects[0].rect, bottom_rect);
        // 上の 18 pt 行は 12 pt 相当に縮小される
        let upper_after_h =
            h.state().doc.template.objects[1].rect[3] - h.state().doc.template.objects[1].rect[1];
        assert!(upper_after_h < upper_initial_h);
    }

    #[test]
    fn font_size_step_buttons_respect_min_max_and_card_bottom() {
        use egui_kittest::kittest::NodeT;

        // 最小・最大ではそれぞれ縮小・拡大ボタンが無効
        let mut min_obj = caption("工種", "工種", false, 0.2);
        if let Body::Caption(c) = &mut min_obj.body {
            Fmt(&mut c.fmt).set_u16(fmt_off::SIZE, FONT_SIZE_MIN);
        }
        let h_min = harness(vec![min_obj], &[0]);
        assert!(
            h_min
                .get_by_label("文字サイズを小さくする")
                .accesskit_node()
                .is_disabled()
        );
        assert!(
            !h_min
                .get_by_label("文字サイズを大きくする")
                .accesskit_node()
                .is_disabled()
        );

        let mut max_obj = caption("工種", "工種", false, 0.2);
        if let Body::Caption(c) = &mut max_obj.body {
            Fmt(&mut c.fmt).set_u16(fmt_off::SIZE, FONT_SIZE_MAX);
        }
        let h_max = harness(vec![max_obj], &[0]);
        assert!(
            !h_max
                .get_by_label("文字サイズを小さくする")
                .accesskit_node()
                .is_disabled()
        );
        assert!(
            h_max
                .get_by_label("文字サイズを大きくする")
                .accesskit_node()
                .is_disabled()
        );

        // カード下端ぎりぎりの部品は拡大ボタンで拒否され、元のサイズと通知を保つ
        let card_h = card_frame(&tpl::Template::default()).height;
        let mut bottom_obj = caption("工種", "工種", false, 0.2);
        bottom_obj.rect = [0.2, card_h - 0.12, 1.2, card_h - 0.01];
        let mut h_bottom = harness(vec![bottom_obj], &[0]);
        let before = tpl::read_fmt_u16(&caption_ref(&h_bottom.state().doc, 0).fmt, fmt_off::SIZE);
        h_bottom.get_by_label("文字サイズを大きくする").click();
        h_bottom.run();
        assert_eq!(
            tpl::read_fmt_u16(&caption_ref(&h_bottom.state().doc, 0).fmt, fmt_off::SIZE),
            before
        );
        assert!(h_bottom.state().doc.notice.is_some());
    }

    #[test]
    fn caption_field_change_syncs_text_and_undoes_in_one_step() {
        // (1) text == field の場合は連動し、Undo 1 回で両方戻る
        let mut h = harness(vec![caption("工種", "工種", false, 0.2)], &[0]);
        h.get_by_label("対応する項目").click();
        h.run();
        h.get_by_label("種別").click();
        h.run();
        assert_eq!(caption_body(&h, 0).field.to_string_lossy(), "種別");
        assert_eq!(caption_body(&h, 0).text.to_string_lossy(), "種別");
        h.state_mut().doc.undo();
        assert_eq!(caption_body(&h, 0).field.to_string_lossy(), "工種");
        assert_eq!(caption_body(&h, 0).text.to_string_lossy(), "工種");

        // (2) text が空、または別の既知項目名の場合も連動する
        for initial_text in ["", "細別"] {
            let mut h = harness(vec![caption(initial_text, "工種", false, 0.2)], &[0]);
            h.get_by_label("対応する項目").click();
            h.run();
            h.get_by_label("種別").click();
            h.run();
            assert_eq!(caption_body(&h, 0).field.to_string_lossy(), "種別");
            assert_eq!(caption_body(&h, 0).text.to_string_lossy(), "種別");
        }

        // (3) 「（なし）」を選んだときは表示文字を消さない
        let mut h = harness(vec![caption("工種", "工種", false, 0.2)], &[0]);
        h.get_by_label("対応する項目").click();
        h.run();
        h.get_by_label("（なし）").click();
        h.run();
        assert_eq!(caption_body(&h, 0).field.to_string_lossy(), "");
        assert_eq!(caption_body(&h, 0).text.to_string_lossy(), "工種");
    }

    #[test]
    fn caption_field_change_protects_custom_text_and_offers_manual_sync() {
        let mut h = harness(vec![caption("カスタム見出し", "工種", false, 0.2)], &[0]);
        h.get_by_label("対応する項目").click();
        h.run();
        h.get_by_label("種別").click();
        h.run();

        assert_eq!(caption_body(&h, 0).field.to_string_lossy(), "種別");
        assert_eq!(caption_body(&h, 0).text.to_string_lossy(), "カスタム見出し");

        // 手動で合わせるボタンが表示され、押すと一致して消える
        h.get_by_label("項目名を表示する文字にする").click();
        h.run();
        assert_eq!(caption_body(&h, 0).text.to_string_lossy(), "種別");
        assert!(h.query_by_label("項目名を表示する文字にする").is_none());
    }

    #[test]
    fn value_caption_field_change_does_not_overwrite_text() {
        let mut h = harness(vec![caption("保持文字", "工種", true, 0.2)], &[0]);
        h.get_by_label("表示する項目").click();
        h.run();
        h.get_by_label("種別").click();
        h.run();

        assert_eq!(caption_body(&h, 0).field.to_string_lossy(), "種別");
        assert_eq!(caption_body(&h, 0).text.to_string_lossy(), "保持文字");
    }

    #[test]
    fn cm_value_detailed_props_edit_and_promote_obj1_to_obj2() {
        // OBJ1（ext = None）の施工管理値を開く
        let mut obj = cm_value_with(1, 0.2);
        obj.tag_version = 1;
        if let Body::CmValue(c) = &mut obj.body {
            c.ext = None;
        }
        assert_eq!(obj.tag_version, 1);
        let mut h = harness(vec![obj], &[0]);

        // 項目名表示・枠線・書式・拡張設定を変更
        h.get_by_label("記号のみ").click();
        h.run();
        assert_eq!(cm_value_body(&h, 0).name_style, 1);

        h.get_by_label("太").click();
        h.run();
        assert_eq!(cm_value_body(&h, 0).border_weight, 2);

        h.get_by_label("文字サイズを大きくする").click();
        h.run();
        assert_eq!(
            tpl::read_fmt_u16(&cm_value_body(&h, 0).fmt, fmt_off::SIZE),
            13
        );

        h.get_by_label("差を表示する").click();
        h.run();
        h.get_by_label("中央").click();
        h.run();
        assert_eq!(h.state().doc.template.objects[0].tag_version, 2);
        assert!(cm_value_body(&h, 0).show_diff());
        assert!(cm_value_body(&h, 0).align_center());

        // バイナリ往復しても拡張設定が欠落しない
        let bytes = h.state().doc.template.to_bytes();
        let parsed = tpl::Template::parse(&bytes).expect("roundtrip promoted OBJ2");
        assert_eq!(parsed.objects[0], h.state().doc.template.objects[0]);

        // Undo で拡張設定変更前に戻る
        h.state_mut().doc.undo();
        assert_eq!(h.state().doc.template.objects[0].tag_version, 1);
        assert!(cm_value_body(&h, 0).ext.is_none());
    }

    #[test]
    fn cm_value_unknown_name_style_is_preserved_and_caption_shows_hint() {
        let mut obj = cm_value_with(1, 0.2);
        if let Body::CmValue(c) = &mut obj.body {
            c.name_style = 99;
        }
        let h = harness(vec![obj], &[0]);
        h.get_by_label_contains("現在の項目名表示値: 99");
        assert_eq!(cm_value_body(&h, 0).name_style, 99);

        // 文字項目で「施工管理値」を選んでいると案内が出る
        let h_cap = harness(vec![caption("施工管理値", "施工管理値", false, 0.2)], &[0]);
        h_cap.get_by_label_contains("ツールバーの「施工管理値」部品を使ってください");
    }

    #[test]
    fn cm_value_partial_edits_preserve_unmodified_face_bytes_and_ext_values() {
        // 1) face の NUL 以降に非ゼロバイトが残る TPL で文字サイズだけ変えても face 32B が一致する
        let mut obj = cm_value_with(1, 0.2);
        let expected_face = {
            let Body::CmValue(c) = &mut obj.body else {
                unreachable!()
            };
            c.face[28] = 0xab;
            c.face[29] = 0xcd;
            c.face
        };
        let mut h = harness(vec![obj], &[0]);
        h.get_by_label("文字サイズを大きくする").click();
        h.run();
        let bytes = h.state().doc.template.to_bytes();
        let parsed = tpl::Template::parse(&bytes).expect("roundtrip face");
        let Body::CmValue(c_after) = &parsed.objects[0].body else {
            unreachable!()
        };
        assert_eq!(c_after.face, expected_face);

        // 2) OBJ2 ext = (0, 2, [row]) で「差を表示する」だけ変えても揃え生値 2 と row が保持される
        let row = [0x5au8; 68];
        let mut obj_diff = cm_value_with(1, 0.2);
        obj_diff.tag_version = 2;
        if let Body::CmValue(c) = &mut obj_diff.body {
            c.ext = Some((0, 2, vec![row]));
        }
        let mut h_diff = harness(vec![obj_diff], &[0]);
        h_diff.get_by_label("差を表示する").click();
        h_diff.run();
        let parsed_diff =
            tpl::Template::parse(&h_diff.state().doc.template.to_bytes()).expect("roundtrip diff");
        let Body::CmValue(c_diff) = &parsed_diff.objects[0].body else {
            unreachable!()
        };
        assert_eq!(c_diff.ext, Some((1, 2, vec![row])));

        // 3) OBJ2 ext = (2, 0, [row]) で「中央」だけ選んでも差表示生値 2 と row が保持される
        let mut obj_align = cm_value_with(1, 0.2);
        obj_align.tag_version = 2;
        if let Body::CmValue(c) = &mut obj_align.body {
            c.ext = Some((2, 0, vec![row]));
        }
        let mut h_align = harness(vec![obj_align], &[0]);
        h_align.get_by_label("中央").click();
        h_align.run();
        let parsed_align = tpl::Template::parse(&h_align.state().doc.template.to_bytes())
            .expect("roundtrip align");
        let Body::CmValue(c_align) = &parsed_align.objects[0].body else {
            unreachable!()
        };
        assert_eq!(c_align.ext, Some((2, 1, vec![row])));
    }

    #[test]
    fn selecting_construction_field_sets_t108_and_syncs_label() {
        let mut h = harness(vec![caption("", "", false, 0.1)], &[0]);
        // ドロップダウンに工事情報セクションと項目が表示される
        h.get_by_label("対応する項目").click();
        h.run();
        assert!(h.query_by_label("── 工事情報 ──").is_some());
        assert!(h.query_by_label("工事名称").is_some());
        h.get_by_label("対応する項目").click();
        h.run();

        // 工事情報項目を直接入力すると、見出しが追従し t108 が -1 になる
        h.get_by_role(egui::accesskit::Role::TextInput).focus();
        h.run();
        h.get_by_role(egui::accesskit::Role::TextInput)
            .type_text("工事名称");
        h.run();
        let Body::Caption(c) = &h.state().doc.template.objects[0].body else {
            unreachable!()
        };
        assert_eq!(c.field.to_string_lossy(), "工事名称");
        assert_eq!(c.text.to_string_lossy(), "工事名称");
        assert_eq!(c.t108, -1);

        // 写真情報に戻すと t108 は 0 に戻る
        h.get_by_label("対応する項目").click();
        h.run();
        h.get_by_label("撮影箇所").click();
        h.run();
        let Body::Caption(c2) = &h.state().doc.template.objects[0].body else {
            unreachable!()
        };
        assert_eq!(c2.field.to_string_lossy(), "撮影箇所");
        assert_eq!(c2.text.to_string_lossy(), "撮影箇所");
        assert_eq!(c2.t108, 0);
    }

    #[test]
    fn pattern_props_changes_kind_rotation_and_preserves_photo_count() {
        let pat = Object::new(
            Body::Picture(tpl::PictureBody::new_pattern(
                tpl::PatternKind::Arrow1,
                0,
                0x0000_00ff,
            )),
            [0.1, 0.1, 1.1, 1.1],
        );
        let mut h = harness(vec![picture(2.0), pat], &[1]);
        h.get_by_label("右回転").click();
        h.run();
        let Body::Picture(p) = &h.state().doc.template.objects[1].body else {
            unreachable!()
        };
        assert_eq!(p.pattern_dir(), 1);
        assert_eq!(p.path.to_string_lossy(), "arw1_2.bmp");

        h.get_by_label("左回転").click();
        h.run();
        h.get_by_label("左回転").click();
        h.run();
        let Body::Picture(p) = &h.state().doc.template.objects[1].body else {
            unreachable!()
        };
        assert_eq!(p.pattern_dir(), 15);
        assert_eq!(p.path.to_string_lossy(), "arw1_16.bmp");

        h.get_by_label("種類").click();
        h.run();
        h.get_by_label("丸囲み").click();
        h.run();
        let Body::Picture(p) = &h.state().doc.template.objects[1].body else {
            unreachable!()
        };
        assert_eq!(p.pattern_kind(), Some(tpl::PatternKind::Circle));
        assert_eq!(p.path.to_string_lossy(), "maru_16.bmp");
        assert_eq!(p.frame_style, 0x004f_0100);
    }

    #[test]
    fn shape_and_poly_props_edit_kind_pen_brush_and_sync_object_kind() {
        let rect = Object::new(
            Body::Shape(tpl::ShapeBody::new(tpl::ShapeKind::Rectangle)),
            [0.1, 0.1, 1.1, 1.1],
        );
        let mut h = harness(vec![rect], &[0]);
        h.get_by_label("4pt").click();
        h.run();
        h.get_by_label("中塗り").click();
        h.run();
        h.get_by_label("形").click();
        h.run();
        h.get_by_label("雲マーク").click();
        h.run();
        let o = &h.state().doc.template.objects[0];
        assert_eq!(o.kind, tpl::KIND_PATTERN);
        let Body::Shape(s) = &o.body else {
            unreachable!()
        };
        assert_eq!(s.base.pen_width, 4);
        assert_eq!(s.base.pen_width_y, 4);
        assert_eq!(s.base.brush, 1);
        assert_eq!(s.shape_kind(), tpl::ShapeKind::Cloud);

        // 多角形のプロパティも表示・編集できる
        let poly = Object::new(
            Body::Poly(tpl::PolyBody::triangle_in([0.1, 0.1, 1.1, 1.1])),
            [0.1, 0.1, 1.1, 1.1],
        );
        let mut hp = harness(vec![poly], &[0]);
        hp.get_by_label_contains("頂点数: 3 点");
        hp.get_by_label("中塗り").click();
        hp.run();
        let Body::Poly(pb) = &hp.state().doc.template.objects[0].body else {
            unreachable!()
        };
        assert_eq!(pb.base.brush, 1);
    }
}

//! 確認・新規作成・名前入力・メッセージの各画面。

use super::*;

impl StudioApp {
    pub(super) fn modals(&mut self, ctx: &egui::Context) {
        let Some(modal) = self.modal.take() else {
            return;
        };
        let mut keep = true;
        let mut next: Option<Modal> = None;
        match modal {
            Modal::NewTemplate {
                mut name,
                mut layout,
                mut start,
                mut corrective,
                mut error,
            } => {
                egui::Modal::new(egui::Id::unique("new")).show(ctx, |ui| {
                    ui.set_width(420.0);
                    ui.heading("新規テンプレート");
                    ui.add_space(6.0);
                    let name_label = ui.label("テンプレート名");
                    ui.add(egui::TextEdit::singleline(&mut name).desired_width(f32::INFINITY))
                        .labelled_by(name_label.id);
                    ui.add_space(6.0);
                    ui.label("カードのレイアウト（1 ページの分割数と用紙の向き）");
                    layout_picker::show(ui, "new-layout", &mut layout);
                    ui.add_space(6.0);
                    ui.radio_value(
                        &mut start,
                        Start::Fields,
                        "写真枠と「工種・種別・写真タイトル…」の行を置いて始める",
                    );
                    ui.radio_value(
                        &mut start,
                        Start::Corrective,
                        "是正前後写真（写真枠 2 つを並べ、それぞれの下に項目の行を置く）",
                    );
                    ui.radio_value(&mut start, Start::Blank, "白紙から始める");
                    let header = Header {
                        cols: layout.0,
                        rows: layout.1,
                        orientation: layout.2 as u32,
                        ..Header::default()
                    };
                    // 是正前後写真は、作る前にカードへ収まるかを確かめ、収まらなければ理由を出して作らせない
                    let corrective_template = (start == Start::Corrective).then(|| {
                        corrective_editor(ui, ctx, &mut corrective, &header);
                        corrective.template(header.clone())
                    });
                    if let Some(Err(e)) = &corrective_template {
                        ui.colored_label(crate::theme::Colors::of_ui(ui).error, e);
                    }
                    if let Some(e) = &error {
                        ui.colored_label(crate::theme::Colors::of_ui(ui).error, e);
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let ready = match &corrective_template {
                            Some(t) => t.is_ok() && !corrective.before.is_empty(),
                            None => true,
                        };
                        if ui.add_enabled(ready, egui::Button::new("作成")).clicked() {
                            match validate_name(&name) {
                                Ok(()) => {
                                    let template = match (start, corrective_template) {
                                        (Start::Corrective, Some(Ok(t))) => t,
                                        (Start::Fields, _) => doc::starter_template(header.clone()),
                                        _ => Template {
                                            header: header.clone(),
                                            ..Default::default()
                                        },
                                    };
                                    let mut d = Document::new(template, name.trim(), None);
                                    d.dirty = true;
                                    self.canvas.cancel_drag();
                                    self.doc = d;
                                    self.view.fit_pending = true;
                                    keep = false;
                                }
                                Err(e) => error = Some(e),
                            }
                        }
                        if ui.button("やめる").clicked() {
                            keep = false;
                        }
                    });
                });
                if keep {
                    next = Some(Modal::NewTemplate {
                        name,
                        layout,
                        start,
                        corrective,
                        error,
                    });
                }
            }
            Modal::ConfirmDiscard(p) => {
                let mut choice = None;
                egui::Modal::new(egui::Id::unique("discard")).show(ctx, |ui| {
                    ui.heading("保存していない変更があります");
                    ui.label(format!("「{}」の変更を保存しますか？", self.doc.name));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("保存する").clicked() {
                            choice = Some(0);
                        }
                        if ui.button("保存しない").clicked() {
                            choice = Some(1);
                        }
                        if ui.button("やめる").clicked() {
                            choice = Some(2);
                        }
                    });
                });
                match choice {
                    Some(0) => {
                        self.save(ctx);
                        if !self.doc.dirty {
                            self.run_pending(p);
                        }
                    }
                    Some(1) => {
                        self.doc.dirty = false;
                        self.run_pending(p);
                    }
                    Some(_) => {}
                    None => next = Some(Modal::ConfirmDiscard(p)),
                }
            }
            Modal::SaveAsName {
                mut name,
                mut error,
            } => {
                egui::Modal::new(egui::Id::unique("saveas")).show(ctx, |ui| {
                    ui.heading("保存");
                    let name_label = ui.label("保存するテンプレートの名前を入力してください");
                    ui.add(egui::TextEdit::singleline(&mut name).desired_width(320.0))
                        .labelled_by(name_label.id);
                    if let Some(e) = &error {
                        ui.colored_label(crate::theme::Colors::of_ui(ui).error, e);
                    }
                    ui.horizontal(|ui| {
                        if ui.button("保存先を選ぶ…").clicked() {
                            match validate_name(&name) {
                                Ok(()) => {
                                    self.doc.name = name.trim().to_string();
                                    keep = false;
                                    self.save_as_dialog(ctx);
                                }
                                Err(e) => error = Some(e),
                            }
                        }
                        if ui.button("やめる").clicked() {
                            keep = false;
                        }
                    });
                });
                if keep && self.modal.is_none() {
                    next = Some(Modal::SaveAsName { name, error });
                }
            }
            Modal::InsertTable { mut spec } => {
                let mut place = false;
                egui::Modal::new(egui::Id::unique("table")).show(ctx, |ui| {
                    ui.set_width(460.0);
                    ui.heading("表組の挿入");
                    ui.label("上から並べる項目を決めて「置く場所を決める」を押し、カード上をドラッグした範囲に等分して置きます。");
                    ui.add_space(6.0);
                    table_spec_editor(ui, ctx, &mut spec, "insert");
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(!spec.rows.is_empty(), egui::Button::new("置く場所を決める"))
                            .clicked()
                        {
                            place = true;
                            keep = false;
                        }
                        if ui.button("やめる").clicked() {
                            keep = false;
                        }
                    });
                });
                if place {
                    self.canvas.table = spec;
                    self.tool = Tool::Table;
                } else if keep {
                    next = Some(Modal::InsertTable { spec });
                }
            }
            Modal::EditTable { region, mut spec } => {
                let mut apply = false;
                egui::Modal::new(egui::Id::unique("edit-table")).show(ctx, |ui| {
                    ui.set_width(460.0);
                    ui.heading("表組の編集");
                    ui.label("項目の追加・削除・並替えや列幅の割合を変更して「反映」を押すと、この表組を更新します（元に戻す 1 回で復元できます）。");
                    ui.add_space(6.0);
                    table_spec_editor(ui, ctx, &mut spec, "edit");
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(!spec.rows.is_empty(), egui::Button::new("反映"))
                            .clicked()
                        {
                            apply = true;
                            keep = false;
                        }
                        if ui.button("やめる").clicked() {
                            keep = false;
                        }
                    });
                });
                if apply {
                    // 列幅の割合に触れていなければ、列境界ドラッグで決めた各セルの位置を保つ
                    let ratio = (spec.label_pct != region.label_pct)
                        .then_some(spec.label_pct as f64 / 100.0);
                    if !self.doc.replace_table_region(&region, &spec.rows, ratio) {
                        self.error(
                            "表組の編集",
                            "編集中に表組が変わったため、反映できませんでした。もう一度ダブルクリックして開き直してください。",
                        );
                    }
                } else if keep {
                    next = Some(Modal::EditTable { region, spec });
                }
            }
            Modal::BulkLabelRename { mut rows } => {
                let mut apply = false;
                egui::Modal::new(egui::Id::unique("bulk-label-rename")).show(ctx, |ui| {
                    ui.set_width(500.0);
                    ui.heading("項目名の一括変更");
                    ui.label("対応する項目ごとの見出し文字をまとめて書き換えます（項目値や固定文字は変更しません。元に戻す 1 回で復元できます）。");
                    ui.add_space(6.0);
                    if rows.is_empty() {
                        ui.label("対応する項目が設定された項目名（見出し）がありません。");
                    } else {
                        let max_height = (ctx.content_rect().height() - 230.0).clamp(120.0, 320.0);
                        egui::ScrollArea::vertical()
                            .id_salt("bulk-label-rows")
                            .max_height(max_height)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                for (i, row) in rows.iter_mut().enumerate() {
                                    ui.horizontal(|ui| {
                                        let title = if row.count >= 2 {
                                            format!("{}（{}件）", row.field, row.count)
                                        } else {
                                            row.field.clone()
                                        };
                                        let label = ui.add_sized(
                                            [160.0, 20.0],
                                            egui::Label::new(title).truncate(),
                                        );
                                        let before = row.text.clone();
                                        let hint = if row.initial.is_none() && !row.edited {
                                            "（混在）"
                                        } else {
                                            "表示する文字"
                                        };
                                        ui.vertical(|ui| {
                                            crate::props::sjis_text_edit(
                                                ui,
                                                ("bulk-label", i),
                                                &mut row.text,
                                                |ui, v| {
                                                    ui.add(
                                                        egui::TextEdit::singleline(v)
                                                            .hint_text(hint)
                                                            .desired_width(220.0),
                                                    )
                                                    .labelled_by(label.id)
                                                },
                                            );
                                        });
                                        if row.text != before {
                                            row.edited = true;
                                        }
                                        let is_default = row.text == row.field
                                            && (row.edited
                                                || row.initial.as_deref()
                                                    == Some(row.field.as_str()));
                                        let reset = ui.add_enabled(
                                            !is_default,
                                            egui::Button::new("既定に戻す"),
                                        );
                                        let reset_clicked = reset.clicked();
                                        let reset_name = format!("{} を既定に戻す", row.field);
                                        let reset_enabled = !is_default;
                                        reset.widget_info(move || {
                                            egui::WidgetInfo::labeled(
                                                egui::Role::Button,
                                                reset_enabled,
                                                reset_name.clone(),
                                            )
                                        });
                                        if reset_clicked {
                                            row.text = row.field.clone();
                                            row.edited = true;
                                        }
                                    });
                                }
                            });
                    }
                    ui.add_space(8.0);
                    let any_resettable = rows.iter().any(|r| {
                        !(r.text == r.field
                            && (r.edited || r.initial.as_deref() == Some(r.field.as_str())))
                    });
                    let any_change = rows.iter().any(doc::BulkLabelRow::has_change);
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(any_change, egui::Button::new("適用"))
                            .clicked()
                        {
                            apply = true;
                            keep = false;
                        }
                        if ui
                            .add_enabled(any_resettable, egui::Button::new("すべて既定に戻す"))
                            .clicked()
                        {
                            for r in &mut rows {
                                r.text = r.field.clone();
                                r.edited = true;
                            }
                        }
                        if ui.button("やめる").clicked() {
                            keep = false;
                        }
                    });
                });
                if apply {
                    let updated = self.doc.apply_bulk_label_rename(&rows);
                    if updated > 0 {
                        self.toast(format!("項目名 {updated} 件を変更しました"), ctx);
                    }
                } else if keep {
                    next = Some(Modal::BulkLabelRename { rows });
                }
            }
            Modal::Message { title, body } => {
                egui::Modal::new(egui::Id::unique("msg")).show(ctx, |ui| {
                    ui.set_max_width(520.0);
                    ui.heading(&title);
                    ui.add_space(4.0);
                    ui.label(&body);
                    ui.add_space(8.0);
                    if ui.button("閉じる").clicked() {
                        keep = false;
                    }
                });
                if keep {
                    next = Some(Modal::Message { title, body });
                }
            }
            Modal::About => {
                egui::Modal::new(egui::Id::unique("about")).show(ctx, |ui| {
                    ui.set_min_width(340.0);
                    ui.set_max_width(480.0);
                    ui.heading(APP_NAME);
                    ui.add_space(4.0);
                    ui.label(format!("バージョン: v{APP_VERSION}"));
                    ui.label(env!("CARGO_PKG_DESCRIPTION"));
                    ui.add_space(4.0);
                    ui.label(format!("ライセンス: {}", env!("CARGO_PKG_LICENSE")));
                    ui.horizontal(|ui| {
                        ui.label("リポジトリ:");
                        ui.hyperlink(env!("CARGO_PKG_REPOSITORY"));
                    });
                    ui.add_space(8.0);
                    if ui.button("閉じる").clicked() {
                        keep = false;
                    }
                });
                if keep {
                    next = Some(Modal::About);
                }
            }
        }
        if self.modal.is_none() {
            self.modal = next;
        }
    }
}

/// 是正前後写真レイアウトの項目（是正前・是正後）と、写真の下に確保する行数
fn corrective_editor(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    spec: &mut CorrectiveSpec,
    header: &Header,
) {
    // 一覧が 2 つ並んでも、作成・取消のボタンが画面の外に出ないよう、一覧ごとの高さを抑える
    let list_height = ((ctx.content_rect().height() - 520.0) / 2.0).clamp(60.0, 240.0);
    ui.add_space(4.0);
    ui.group(|ui| {
        ui.label("是正前の写真の下に並べる項目");
        field_rows_editor(
            ui,
            &mut spec.before,
            "corrective-before",
            "是正前 ",
            list_height,
        );
        ui.add_space(4.0);
        if ui
            .checkbox(&mut spec.same_after, "是正後も同じ項目にする")
            .changed()
            && !spec.same_after
        {
            // 分けたときは、是正前の項目から編集を始める
            spec.after = spec.before.clone();
        }
        if !spec.same_after {
            ui.label("是正後の写真の下に並べる項目");
            field_rows_editor(
                ui,
                &mut spec.after,
                "corrective-after",
                "是正後 ",
                list_height,
            );
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let min = spec.min_rows().max(1);
            spec.rows = spec.rows.max(min);
            let label = ui.label("写真の下に確保する行数");
            ui.add(egui::DragValue::new(&mut spec.rows).range(min..=TABLE_MAX_ROWS))
                .labelled_by(label.id);
            if let Some(max) = crate::corrective::max_rows(header) {
                ui.label(format!("（このカードでは {max} 行まで）"));
            }
        });
        ui.label(
            "写真は 4:3 で、行の領域を除いた高さと列の幅に収まる大きさになります（本体と同じ）。",
        );
    });
}

/// 「表組の挿入」「表組の編集」モーダル共通の項目一覧・列幅設定 UI。
/// `scope` は挿入・編集の両モーダルでウィジェットの識別子が重ならないようにするための区別
fn table_spec_editor(ui: &mut egui::Ui, ctx: &egui::Context, spec: &mut TableSpec, scope: &str) {
    // 行が多くても、確定・取消のボタンが画面の外に出ないよう、一覧は高さを抑えてスクロールさせる
    let rows_height = (ctx.content_rect().height() - 340.0).clamp(80.0, 520.0);
    field_rows_editor(ui, &mut spec.rows, scope, "", rows_height);
    ui.horizontal(|ui| {
        let pct = ui.label("項目名の列の幅");
        ui.add(
            egui::DragValue::new(&mut spec.label_pct)
                .range(10..=60)
                .clamp_existing_to_range(false)
                .suffix(" %"),
        )
        .labelled_by(pct.id);
    });
}

/// 上から並べる項目の一覧（プリセット・項目の選択・並替え・削除・追加）。一覧は `max_height` を超えるとスクロールする。
/// `who` は、1 つの画面に一覧が 2 つ並ぶとき（是正前・是正後）に行やボタンの名前の頭に付けて区別する（無ければ空）
fn field_rows_editor(
    ui: &mut egui::Ui,
    rows: &mut Vec<doc::TableRow>,
    scope: &str,
    who: &str,
    max_height: f32,
) {
    let preset_label = ui.label("プリセット（実物のテンプレートによくある並び）");
    egui::ComboBox::from_id_salt((scope, "table-preset"))
        .width(ui.available_width() - 24.0)
        .selected_text("選ぶと、下の項目をこの並びに入れ替えます")
        .show_ui(ui, |ui| {
            for (name, fields) in doc::TABLE_PRESETS {
                if ui.selectable_label(false, *name).clicked() {
                    *rows = doc::rows_for_fields(fields, rows);
                }
            }
        })
        .response
        .labelled_by(preset_label.id);
    ui.add_space(6.0);
    let n = rows.len();
    let mut op: Option<(usize, i32)> = None;
    egui::ScrollArea::vertical()
        .id_salt((scope, "table-rows"))
        .max_height(max_height)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            for (i, table_row) in rows.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    let row = ui.label(format!("{who}{} 行目", i + 1));
                    egui::ComboBox::from_id_salt((scope, "table-field", i))
                        .width(200.0)
                        .selected_text(table_row.field.clone())
                        .show_ui(ui, |ui| {
                            crate::props::show_field_combo_items(ui, &mut table_row.field, false);
                        })
                        .response
                        .labelled_by(row.id);
                    // 同じ「↑」が並ぶので、行ごとの名前を付けて、押したかどうかを返す
                    let named = |r: egui::Response, name: String| {
                        let clicked = r.clicked();
                        r.widget_info(move || {
                            egui::WidgetInfo::labeled(egui::Role::Button, true, name.clone())
                        });
                        clicked
                    };
                    if named(
                        ui.add_enabled(i > 0, egui::Button::new("↑")),
                        format!("{who}{} 行目を上へ", i + 1),
                    ) {
                        op = Some((i, -1));
                    }
                    if named(
                        ui.add_enabled(i + 1 < n, egui::Button::new("↓")),
                        format!("{who}{} 行目を下へ", i + 1),
                    ) {
                        op = Some((i, 1));
                    }
                    if named(ui.button("✕"), format!("{who}{} 行目を削除", i + 1)) {
                        op = Some((i, 0));
                    }
                });
            }
        });
    match op {
        Some((i, 0)) => {
            rows.remove(i);
        }
        Some((i, d)) => rows.swap(i, (i as i32 + d) as usize),
        None => {}
    }
    if ui
        .add_enabled(
            rows.len() < TABLE_MAX_ROWS,
            egui::Button::new(format!("{who}行を追加")),
        )
        .clicked()
    {
        let next = rows
            .last()
            .map(|l| doc::next_row_field(&l.field))
            .unwrap_or(doc::KNOWN_FIELDS[0]);
        rows.push(doc::TableRow::new(next));
    }
}

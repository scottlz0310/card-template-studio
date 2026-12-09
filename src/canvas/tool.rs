//! 配置ツールと、ドラッグで部品を置く操作。

use crate::doc::{Document, TableRow, rows_for_fields};
use crate::tpl::MM_PER_INCH;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Select,
    Picture,
    Label,
    Value,
    Row,
    /// 表組（複数行）。項目と列の比率は `TableSpec`
    Table,
    /// 施工管理値（種類 5, CCMValueObject）
    CmValue,
    /// 参考図（種類 6, CDraftObject）
    Draft,
    /// 図形（種類 7・8: 四角・角丸・楕円・直線・矢印・雲マーク）
    Shape,
    /// パターン（種類 2 のパターンオブジェクト: 矢印・丸囲み）
    Pattern,
}

/// 「表組の挿入」「表組の編集」で決めた内容。行を上から並べ、項目名の列は幅の `label_pct` %
#[derive(Clone, Debug, PartialEq)]
pub struct TableSpec {
    pub rows: Vec<TableRow>,
    pub label_pct: u32,
}

impl TableSpec {
    pub fn fields(&self) -> Vec<String> {
        self.rows.iter().map(|r| r.field.clone()).collect()
    }
}

impl Default for TableSpec {
    fn default() -> Self {
        Self {
            rows: rows_for_fields(crate::doc::TABLE_PRESETS[0].1, &[]),
            label_pct: 32,
        }
    }
}

/// 表組の 1 行の既定の高さ（mm）。クリックで置くときの高さは、これに行数を掛ける
const TABLE_ROW_MM: f64 = 5.0;

impl Tool {
    pub fn label(self) -> &'static str {
        match self {
            Tool::Select => "選択",
            Tool::Picture => "写真枠",
            Tool::Label => "項目名・文字",
            Tool::Value => "項目値",
            Tool::Row => "項目の行（名＋値）",
            Tool::Table => "表組",
            Tool::CmValue => "施工管理値",
            Tool::Draft => "参考図",
            Tool::Shape => "図形",
            Tool::Pattern => "パターン",
        }
    }
    pub fn hint(self) -> &'static str {
        match self {
            Tool::Select => {
                "クリックで選択、ドラッグで移動。Ctrl+クリックで追加・解除、Shift+クリックで範囲選択、何もない所をドラッグで範囲選択"
            }
            Tool::Picture => "カード上をドラッグして写真枠を描きます",
            Tool::Label => "ドラッグして固定の文字（項目名など）を置きます",
            Tool::Value => "ドラッグしてデータを表示する欄（項目値）を置きます",
            Tool::Row => "ドラッグして「項目名＋項目値」の 1 行を置きます",
            Tool::Table => {
                "ドラッグした範囲に、決めた項目の表組を等分して置きます（クリックなら既定の大きさ）"
            }
            Tool::CmValue => "ドラッグして施工管理値の表（設計値・実測値など）を置きます",
            Tool::Draft => {
                "ドラッグして参考図の枠を置きます（アルバムで、参考図を結び付けた写真を貼ると入ります）"
            }
            Tool::Shape => "ドラッグして図形（四角・角丸・楕円・直線・矢印・雲マーク）を置きます",
            Tool::Pattern => "ドラッグしてパターン（矢印・丸囲み）を置きます",
        }
    }
}

pub(super) fn default_size(tool: Tool, table: &TableSpec) -> (f64, f64) {
    let mm = |v: f64| v / MM_PER_INCH;
    match tool {
        Tool::Picture | Tool::Draft => (mm(80.0), mm(60.0)),
        Tool::Row => (mm(70.0), mm(5.0)),
        Tool::Table => (mm(70.0), mm(TABLE_ROW_MM * table.rows.len().max(1) as f64)),
        Tool::CmValue => (mm(70.0), mm(20.0)),
        Tool::Shape => (mm(30.0), mm(20.0)),
        Tool::Pattern => (mm(25.0), mm(25.0)),
        _ => (mm(25.0), mm(5.0)),
    }
}

pub(super) fn place(
    doc: &mut Document,
    tool: Tool,
    a: (f64, f64),
    b: (f64, f64),
    table: &TableSpec,
) {
    let mut r = [a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)];
    let (dw, dh) = default_size(tool, table);
    // 小さすぎる（クリックに近い）ときは既定の大きさ
    if r[2] - r[0] < 2.0 / MM_PER_INCH {
        r[2] = r[0] + dw;
    }
    if r[3] - r[1] < 2.0 / MM_PER_INCH {
        r[3] = r[1] + dh;
    }
    match tool {
        Tool::Picture => {
            doc.add_picture(r);
        }
        Tool::Label => {
            doc.add_caption("項目名", "", false, r);
        }
        Tool::Value => {
            doc.add_caption("", "写真タイトル", true, r);
        }
        Tool::Row => {
            let w = r[2] - r[0];
            let (a, b) = doc.add_field_row(
                "写真タイトル",
                (r[0], r[1]),
                w * 0.32,
                w * 0.68,
                r[3] - r[1],
            );
            doc.selection = [a, b].into();
        }
        Tool::Table => {
            doc.add_field_table(&table.fields(), r, table.label_pct as f64 / 100.0);
        }
        Tool::CmValue => {
            doc.add_cm_value(r);
        }
        Tool::Draft => {
            doc.add_draft(r);
        }
        Tool::Shape => {
            doc.add_shape(crate::tpl::ShapeKind::Rectangle, r);
        }
        Tool::Pattern => {
            doc.add_pattern(crate::tpl::PatternKind::Arrow1, 0, 0x0000_00ff, r);
        }
        Tool::Select => {}
    }
}

//! 操作中の状態と、呼び出し側へ返す操作。

use super::geometry::Handle;
use super::tool::{TableSpec, Tool};

/// ドラッグ中の操作。座標はインチ（`Pan` だけは画面の px）
pub(super) enum Drag {
    Move {
        start: (f64, f64),
        origin: Vec<(usize, [f64; 4])>,
    },
    Resize {
        idx: usize,
        handle: Handle,
        orig: [f64; 4],
    },
    MultiResize {
        handle: Handle,
        orig_bounds: [f64; 4],
        origin: Vec<(usize, [f64; 4])>,
    },
    ColumnDivider {
        pairs: Vec<(usize, usize)>,
        orig_x: f64,
        min_x: f64,
        max_x: f64,
        min_y: f64,
        max_y: f64,
    },
    Marquee {
        start: (f64, f64),
    },
    Pan {
        last: (f32, f32),
    },
    Place {
        tool: Tool,
        start: (f64, f64),
    },
}

#[derive(Default)]
pub struct CanvasState {
    pub(super) drag: Option<Drag>,
    pub(super) guides_x: Vec<f64>,
    pub(super) guides_y: Vec<f64>,
    pub cursor_inch: Option<(f64, f64)>,
    /// ダブルクリックで文字欄を編集したい合図（プロパティ欄が拾う）
    pub focus_text: bool,
    pub status: Option<String>,
    /// 表組ツールで置く内容（「表組の挿入」で決める）
    pub table: TableSpec,
}

impl CanvasState {
    #[cfg(test)]
    pub fn is_column_divider_drag(&self) -> bool {
        matches!(self.drag, Some(Drag::ColumnDivider { .. }))
    }

    /// 部品の削除・並べ替え・Undo 等で添字が変わり得る前に、進行中のドラッグを終了する
    pub fn cancel_drag(&mut self) {
        self.drag = None;
        self.guides_x.clear();
        self.guides_y.clear();
        self.status = None;
    }
}

pub enum CanvasAction {
    None,
    ContextDuplicate,
    ContextDelete,
    ContextFront,
    ContextBack,
    EditTable(crate::doc::TableRegion),
}

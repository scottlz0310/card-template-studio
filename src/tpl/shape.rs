//! 図形オブジェクト（種類 7 `CDrawRect`・種類 8 `CDrawPattern`・種類 9 `CDrawPoly`）および
//! 透過保持する種類 4 `CDrawObject` の読み書きとデータ型。

use super::KIND_DRAW_OBJECT;
use super::body::Body;
use super::error::Result;
use super::io::{Reader, Writer};
use super::object::Object;

/// 図形の共通部分（CDrawObj 0x421230 / 0x421170。MFC DRAWCLI と同じ並び、45 バイト）
#[derive(Clone, Debug, PartialEq)]
pub struct DrawBase {
    pub raw_90: u32,
    pub raw_94: u32,
    /// +0x98: 多角形（CDrawPoly）では 1、その他は 0（実機確認）
    pub raw_98: u8,
    /// +0x9c: 線あり（0 / 1）
    pub pen: u32,
    /// LOGPEN: 線種（既定 6 = PS_INSIDEFRAME）, 太さ x (pt, 0x421380 で /72), 太さ y, 色 (COLORREF)
    pub pen_style: u32,
    pub pen_width: i32,
    pub pen_width_y: i32,
    pub pen_color: u32,
    /// +0xb0: 塗りつぶしあり（0 / 1）
    pub brush: u32,
    /// LOGBRUSH: 種類（既定 0 = BS_SOLID）, 色 (COLORREF), ハッチ
    pub brush_style: u32,
    pub brush_color: u32,
    pub brush_hatch: u32,
}

impl Default for DrawBase {
    fn default() -> Self {
        Self {
            raw_90: 0,
            raw_94: 0,
            raw_98: 0,
            pen: 1,
            pen_style: 6,
            pen_width: 1,
            pen_width_y: 1,
            pen_color: 0,
            brush: 0,
            brush_style: 0,
            brush_color: 0,
            brush_hatch: 0,
        }
    }
}

/// 図形の形（CDrawRect +0xc0, 0x4247a0 の分岐 + CDrawPattern 雲マーク + CDrawPoly 多角形）
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeKind {
    Rectangle,
    RoundRect,
    Ellipse,
    Line,
    Arrow,
    Cloud,
    Polygon,
}

impl ShapeKind {
    /// `ShapeBody` で切り替えられる 6 種類（種類 7 の 5 種 + 種類 8 の雲マーク）
    pub const EDITABLE_SHAPES: &[Self] = &[
        Self::Rectangle,
        Self::RoundRect,
        Self::Ellipse,
        Self::Line,
        Self::Arrow,
        Self::Cloud,
    ];

    pub fn from_u32(v: u32) -> Self {
        match v {
            1 => Self::RoundRect,
            2 => Self::Ellipse,
            3 => Self::Line,
            4 => Self::Arrow,
            _ => Self::Rectangle,
        }
    }

    pub fn to_rect_u32(self) -> u32 {
        match self {
            Self::RoundRect => 1,
            Self::Ellipse => 2,
            Self::Line => 3,
            Self::Arrow => 4,
            Self::Rectangle | Self::Cloud | Self::Polygon => 0,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Rectangle => "四角形",
            Self::RoundRect => "角丸四角形",
            Self::Ellipse => "楕円",
            Self::Line => "直線",
            Self::Arrow => "矢印",
            Self::Cloud => "雲マーク",
            Self::Polygon => "多角形",
        }
    }

    /// 中塗り（塗りつぶし）が効く図形か
    pub fn supports_fill(self) -> bool {
        !matches!(self, Self::Line | Self::Arrow)
    }
}

/// 図形（種類 7 `CDrawRect` / 種類 8 `CDrawPattern` = 雲マーク）の本体
#[derive(Clone, Debug, PartialEq)]
pub struct ShapeBody {
    pub base: DrawBase,
    /// +0xc0: 0=四角, 1=角丸, 2=楕円, 3=直線, 4=矢印（未編集時は生値保持）
    pub shape: u32,
    /// 未確定の 4 つの u32（実機既定: [0, 1, 8, 8]）
    pub extra: [u32; 4],
    /// 角丸の比率（幅・高さに掛ける。実機既定: (0.3, 0.3)）
    pub round: (f64, f64),
    /// 種類 8（`CDrawPattern`、雲マーク）の末尾 u32。`None` なら種類 7（`CDrawRect`）
    pub pattern_kind: Option<u32>,
}

impl ShapeBody {
    pub fn new(kind: ShapeKind) -> Self {
        Self {
            base: DrawBase::default(),
            shape: kind.to_rect_u32(),
            extra: [0, 1, 8, 8],
            round: (0.3, 0.3),
            pattern_kind: (kind == ShapeKind::Cloud).then_some(0),
        }
    }

    pub fn shape_kind(&self) -> ShapeKind {
        if self.pattern_kind.is_some() {
            ShapeKind::Cloud
        } else {
            ShapeKind::from_u32(self.shape)
        }
    }

    pub fn set_shape_kind(&mut self, kind: ShapeKind) {
        if kind == ShapeKind::Cloud {
            self.shape = 0;
            if self.pattern_kind.is_none() {
                self.pattern_kind = Some(0);
            }
        } else {
            self.shape = kind.to_rect_u32();
            self.pattern_kind = None;
        }
    }
}

/// 多角形（種類 9 `CDrawPoly`）の本体
#[derive(Clone, Debug, PartialEq)]
pub struct PolyBody {
    pub base: DrawBase,
    /// 頂点座標（インチ）
    pub points: Vec<(f64, f64)>,
}

impl PolyBody {
    /// 指定矩形内に収まる既定の三角形を作る
    pub fn triangle_in(rect: [f64; 4]) -> Self {
        let [l, t, r, b] = [
            rect[0].min(rect[2]),
            rect[1].min(rect[3]),
            rect[0].max(rect[2]),
            rect[1].max(rect[3]),
        ];
        Self {
            base: DrawBase {
                raw_98: 1,
                ..DrawBase::default()
            },
            points: vec![((l + r) * 0.5, t), (r, b), (l, b)],
        }
    }

    /// すべての頂点を平行移動する
    pub fn translate(&mut self, dx: f64, dy: f64) {
        for (x, y) in &mut self.points {
            *x += dx;
            *y += dy;
        }
    }

    /// 外接矩形が `old` から `new` へ変わったのに合わせて、各頂点をアフィン変換する。
    /// 反転した `rect`（`l > r` / `t > b`）へ正規化済み矩形を渡したときに頂点が鏡像反転しないよう、
    /// 双方を正規化した外接矩形基準で変換する。
    pub fn scale_to_rect(&mut self, old: [f64; 4], new: [f64; 4]) {
        let old = [
            old[0].min(old[2]),
            old[1].min(old[3]),
            old[0].max(old[2]),
            old[1].max(old[3]),
        ];
        let new = [
            new[0].min(new[2]),
            new[1].min(new[3]),
            new[0].max(new[2]),
            new[1].max(new[3]),
        ];
        let (ow, oh) = (old[2] - old[0], old[3] - old[1]);
        let (nw, nh) = (new[2] - new[0], new[3] - new[1]);
        for (x, y) in &mut self.points {
            *x = if ow.abs() > 1e-9 {
                new[0] + (*x - old[0]) / ow * nw
            } else {
                *x + (new[0] - old[0])
            };
            *y = if oh.abs() > 1e-9 {
                new[1] + (*y - old[1]) / oh * nh
            } else {
                *y + (new[1] - old[1])
            };
        }
    }
}

/// 図形（種類 7・8・9）を画面に描くための読み取り結果
#[derive(Clone, Debug)]
pub struct ShapeView {
    pub shape: ShapeKind,
    pub base: DrawBase,
    /// 角丸の比率（幅・高さに掛ける）
    pub round: (f64, f64),
    /// 多角形の点（インチ）
    pub points: Vec<(f64, f64)>,
}

impl Object {
    /// 図形（種類 7・8・9）を画面に描くためのビューを返す
    pub fn shape_view(&self) -> Option<ShapeView> {
        match &self.body {
            Body::Shape(s) => Some(ShapeView {
                shape: s.shape_kind(),
                base: s.base.clone(),
                round: s.round,
                points: Vec::new(),
            }),
            Body::Poly(p) => Some(ShapeView {
                shape: ShapeKind::Polygon,
                base: p.base.clone(),
                round: (0.0, 0.0),
                points: p.points.clone(),
            }),
            _ => None,
        }
    }
}

pub(super) fn read_base(r: &mut Reader) -> Result<DrawBase> {
    Ok(DrawBase {
        raw_90: r.u32()?,
        raw_94: r.u32()?,
        raw_98: r.u8()?,
        pen: r.u32()?,
        pen_style: r.u32()?,
        pen_width: r.i32()?,
        pen_width_y: r.i32()?,
        pen_color: r.u32()?,
        brush: r.u32()?,
        brush_style: r.u32()?,
        brush_color: r.u32()?,
        brush_hatch: r.u32()?,
    })
}

pub(super) fn write_base(w: &mut Writer, b: &DrawBase) {
    w.u32(b.raw_90);
    w.u32(b.raw_94);
    w.u8(b.raw_98);
    w.u32(b.pen);
    w.u32(b.pen_style);
    w.i32(b.pen_width);
    w.i32(b.pen_width_y);
    w.u32(b.pen_color);
    w.u32(b.brush);
    w.u32(b.brush_style);
    w.u32(b.brush_color);
    w.u32(b.brush_hatch);
}

pub(super) fn read_shape_body(r: &mut Reader, has_pattern_kind: bool) -> Result<ShapeBody> {
    let base = read_base(r)?;
    let shape = r.u32()?;
    let extra = [r.u32()?, r.u32()?, r.u32()?, r.u32()?];
    let round = (r.f64()?, r.f64()?);
    let pattern_kind = if has_pattern_kind {
        Some(r.u32()?)
    } else {
        None
    };
    Ok(ShapeBody {
        base,
        shape,
        extra,
        round,
        pattern_kind,
    })
}

pub(super) fn write_shape_body(w: &mut Writer, s: &ShapeBody) {
    write_base(w, &s.base);
    w.u32(s.shape);
    for v in s.extra {
        w.u32(v);
    }
    w.f64(s.round.0);
    w.f64(s.round.1);
    if let Some(pk) = s.pattern_kind {
        w.u32(pk);
    }
}

pub(super) fn read_poly_body(r: &mut Reader) -> Result<PolyBody> {
    let base = read_base(r)?;
    let n = r.u32()? as usize;
    if n > 100_000 {
        return Err(r.err("点の数が大きすぎます"));
    }
    let mut points = Vec::with_capacity(n.min(1024));
    for _ in 0..n {
        points.push((r.f64()?, r.f64()?));
    }
    Ok(PolyBody { base, points })
}

pub(super) fn write_poly_body(w: &mut Writer, p: &PolyBody) {
    write_base(w, &p.base);
    w.u32(p.points.len() as u32);
    for &(x, y) in &p.points {
        w.f64(x);
        w.f64(y);
    }
}

/// 透過保持する種類 4（`CDrawObject`）の本体を読み飛ばす（中身は保持するだけで解釈しない）
pub(super) fn skip_passthrough_body(r: &mut Reader, kind: u32) -> Result<()> {
    if kind == KIND_DRAW_OBJECT {
        // CDrawObject: u16 ×3, 8 バイト, u32 ×2（0x426840）
        r.bytes(22)?;
        Ok(())
    } else {
        Err(r.err(format!("未対応の透過オブジェクト種類 {kind}")))
    }
}

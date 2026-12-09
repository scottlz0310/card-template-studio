//! カード上の 1 つのオブジェクト。

use super::body::Body;
use super::{
    KIND_CAPTION, KIND_CM_VALUE, KIND_DRAFT, KIND_DRAW_OBJECT, KIND_PATTERN, KIND_PICTURE,
    KIND_POLY, KIND_RECT,
};

/// カード上の 1 つのオブジェクト（44 バイトのヘッダ + 本体）
#[derive(Clone, Debug, PartialEq)]
pub struct Object {
    /// タグ 'OBJn' の n（1..3）。読み込み時は +0x5c に入る（0x41af10）
    pub tag_version: u8,
    pub kind: u32,
    /// ヘッダ 2 番目の値（+0x88）。文字項目がどの写真に属するか（1 始まり, 0 = なし）
    pub link: u32,
    /// left, top, right, bottom（インチ。線は向きを保つため正規化しない）
    pub rect: [f64; 4],
    pub body: Body,
    /// OBJ3 のときだけ本体の後ろに続く u32（+0x8c, 0x40b200 / 0x40d230）
    pub trailer: Option<u32>,
}

impl Object {
    /// 新しい写真枠・文字項目を作る（タグの版はサンプルと本体の書き方に合わせる:
    /// 写真枠は版 10 = 'OBJ1'（0x42ae80）、文字項目は 'OBJ2'（0x407660））
    pub fn new(body: Body, rect: [f64; 4]) -> Self {
        let (kind, tag_version, trailer) = match &body {
            Body::Picture(_) => (KIND_PICTURE, 1, None),
            Body::Caption(_) => (KIND_CAPTION, 2, None),
            Body::CmValue(c) => (KIND_CM_VALUE, if c.ext.is_some() { 2 } else { 1 }, None),
            // 本体が書いた参考図は 'OBJ1'（実機 2026-12-04）
            Body::Draft(_) => (KIND_DRAFT, 1, None),
            // 本体が書いた図形は 'OBJ3' + trailer 0（実機 2026-12-09）
            Body::Shape(s) => (
                if s.pattern_kind.is_some() {
                    KIND_PATTERN
                } else {
                    KIND_RECT
                },
                3,
                Some(0),
            ),
            Body::Poly(_) => (KIND_POLY, 3, Some(0)),
            Body::Passthrough(_) => unreachable!("透過保持のオブジェクトは読み込みでしか作らない"),
        };
        Self {
            tag_version,
            kind,
            link: 0,
            rect,
            body,
            trailer,
        }
    }

    /// 本体が付ける「版」（10/11/12）。ヘッダ sub_version の計算に使う
    pub fn object_version(&self) -> u32 {
        match (&self.body, self.kind) {
            // 図形の版は常に 12（0x421050）
            (Body::Shape(_) | Body::Poly(_), _)
            | (Body::Passthrough(_), KIND_RECT | KIND_PATTERN | KIND_POLY) => 12,
            // 文字項目は +0x8c==1 のとき 12、それ以外 10（0x41af30）。'OBJ2' は 10 の印
            (Body::Caption(_), _) => {
                if self.tag_version >= 3 {
                    12
                } else {
                    10
                }
            }
            _ => match self.tag_version {
                0 | 1 => 10,
                2 => 11,
                _ => 12,
            },
        }
    }

    pub fn kind_label(&self) -> &'static str {
        match (&self.body, self.kind) {
            (Body::Picture(p), _) => {
                if p.is_pattern() {
                    "パターン"
                } else {
                    "写真枠"
                }
            }
            (Body::Caption(c), _) => {
                if c.is_value_cell() {
                    "項目値"
                } else {
                    "文字"
                }
            }
            (Body::CmValue(_), _) => "施工管理値",
            (Body::Draft(_), _) => "参考図",
            (Body::Shape(s), _) => s.shape_kind().label(),
            (Body::Poly(_), _) => "多角形",
            (Body::Passthrough(_), KIND_DRAW_OBJECT) => "部品",
            (Body::Passthrough(_), _) => "図形",
        }
    }

    /// 透過保持していて編集できないオブジェクトか
    pub fn is_passthrough(&self) -> bool {
        matches!(self.body, Body::Passthrough(_))
    }

    /// 通常の写真枠か（種類 2 のうち、パターンオブジェクトを除いたもの）
    pub fn is_photo_frame(&self) -> bool {
        matches!(&self.body, Body::Picture(p) if !p.is_pattern())
    }

    pub fn normalized(&self) -> [f64; 4] {
        let [l, t, r, b] = self.rect;
        [l.min(r), t.min(b), l.max(r), t.max(b)]
    }

    /// 矩形を変更する。多角形（`Body::Poly`）の場合は各頂点も矩形に追従して変換する
    pub fn set_rect(&mut self, new_rect: [f64; 4]) {
        let old = self.rect;
        self.rect = new_rect;
        if let Body::Poly(p) = &mut self.body {
            p.scale_to_rect(old, new_rect);
        }
    }

    /// 平行移動する。多角形（`Body::Poly`）の場合は各頂点も平行移動する
    pub fn translate(&mut self, dx: f64, dy: f64) {
        self.rect[0] += dx;
        self.rect[1] += dy;
        self.rect[2] += dx;
        self.rect[3] += dy;
        if let Body::Poly(p) = &mut self.body {
            p.translate(dx, dy);
        }
    }

    /// 図形（`Body::Shape`）の形を切り替え、`kind`（種類 7 / 8）も同期する
    pub fn set_shape_kind(&mut self, shape: super::shape::ShapeKind) {
        if let Body::Shape(s) = &mut self.body {
            s.set_shape_kind(shape);
            self.kind = if s.pattern_kind.is_some() {
                KIND_PATTERN
            } else {
                KIND_RECT
            };
        }
    }
}

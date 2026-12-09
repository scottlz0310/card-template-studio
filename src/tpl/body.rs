//! 写真枠・文字項目・施工管理値の本体。

use super::format::{FMT_LEN, default_format};
use super::text::{SjisString, string_to_fixed};

/// 写真枠（種類 2, CPictureObject 0x42f840 / 0x42d610）
#[derive(Clone, Debug, PartialEq)]
pub struct PictureBody {
    pub crop: [u8; 32],
    /// +0xb8: 下位 4 ビット = 枠の形（`PictureShape`）、bit 4〜7 = 枠線の太さ（`PictureBorder`）。
    /// それより上のビットは見た目に効かないが、読んだまま保持する（実機の差分実験、#18 / #25）
    pub frame_style: u32,
    /// +0xbc: 枠線の色（COLORREF）。枠線の太さが 0 のときは使われない
    pub border_color: u32,
    /// 写真の GUID（テンプレートでは空か "0"）
    pub guid: SjisString,
    pub c4: SjisString,
    /// 写真ファイルのパス
    pub path: SjisString,
    pub cc: u32,
    pub d0: u32,
    pub d4: u32,
    pub d8: u32,
    pub dc: SjisString,
    pub e0: u32,
    pub e4: SjisString,
    pub e8: u32,
    /// 版 11 以上（OBJ2/OBJ3）のときだけ保存される
    pub ec: Option<u32>,
}

impl Default for PictureBody {
    fn default() -> Self {
        Self {
            crop: [0; 32],
            frame_style: 0,
            border_color: 0,
            guid: SjisString::default(),
            c4: SjisString::default(),
            path: SjisString::default(),
            cc: 0,
            d0: 0,
            d4: 0,
            d8: 0,
            dc: SjisString::default(),
            e0: 0xffff_ffff,
            e4: SjisString::default(),
            e8: 3,
            ec: None,
        }
    }
}

/// 参考図（種類 6, CDraftObject）の本体（保存・読込 0x41d320）。
///
/// 並びは写真枠の本体から写真のパスと +0xec を除いたものと同じ形で、実機（2026-12-04, 写真に結び付けた
/// 2000×800 の参考図をテンプレートとして登録）では、画像の大きさ以外は下の既定値のとおりだった。
/// 画像の大きさを書き換えても、本体のテンプレートのプレビューは変わらなかった。
/// 意味の分からない値は、読んだまま保持して書き戻す
#[derive(Clone, Debug, PartialEq)]
pub struct DraftBody {
    pub head: [u8; 32],
    pub u0: u32,
    pub u1: u32,
    pub s0: SjisString,
    pub s1: SjisString,
    pub u2: u32,
    pub u3: u32,
    /// 結び付けた参考図の画像の幅・高さ（ピクセル）。写真枠の +0xd4 / +0xd8 と同じ位置
    pub image_w: u32,
    pub image_h: u32,
    /// 実機では "0"。書き換えても本体のテンプレートのプレビューは変わらなかった
    pub s2: SjisString,
    /// 本体のプレビューは「参考図 (値+1)枚目」と描く（0 始まり）。写真に結び付けた参考図の何枚目が入るかを
    /// 表すと読めるが、2 枚目以降の画像が実際に入ることは未確認
    /// （実機で 0 → 1枚目、1 → 2枚目）
    pub index: u32,
    pub s3: SjisString,
    /// 実機では 3（写真枠の +0xe8 と同じ値）。書き換えてもプレビューは変わらなかった
    pub u5: u32,
}

impl Default for DraftBody {
    fn default() -> Self {
        Self {
            head: [0; 32],
            u0: 0,
            u1: 0,
            s0: SjisString::default(),
            s1: SjisString::default(),
            u2: 0,
            u3: 0,
            image_w: 0,
            image_h: 0,
            s2: SjisString::from_str("0"),
            index: 0,
            s3: SjisString::default(),
            u5: 3,
        }
    }
}

/// 新規の文字項目のフォント。本体（Ver.25）が新規に作る文字項目と同じ
pub const DEFAULT_FACE: &str = "メイリオ";

/// 写真枠の形（`frame_style` の下位 4 ビット）。範囲外（4〜15）は本体が四角で描く
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PictureShape {
    Rect,
    Rounded,
    Ellipse,
}

impl PictureShape {
    pub const ALL: [Self; 3] = [Self::Rect, Self::Rounded, Self::Ellipse];

    pub fn label(self) -> &'static str {
        match self {
            Self::Rect => "四角",
            Self::Rounded => "角丸",
            Self::Ellipse => "楕円",
        }
    }

    /// 書き込む値（`3` も楕円に見えるが、書き戻すのは `2`）
    fn bits(self) -> u32 {
        match self {
            Self::Rect => 0,
            Self::Rounded => 1,
            Self::Ellipse => 2,
        }
    }
}

/// 写真枠の枠線の太さ（`frame_style` の bit 4〜7）。範囲外（4〜15）は枠線なし
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PictureBorder {
    None,
    Thin,
    Medium,
    Thick,
}

impl PictureBorder {
    pub const ALL: [Self; 4] = [Self::None, Self::Thin, Self::Medium, Self::Thick];

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "なし",
            Self::Thin => "細い",
            Self::Medium => "中",
            Self::Thick => "太い",
        }
    }

    fn bits(self) -> u32 {
        match self {
            Self::None => 0,
            Self::Thin => 1,
            Self::Medium => 2,
            Self::Thick => 3,
        }
    }
}

/// パターンオブジェクト（本体の「オブジェクト → パターンの追加…」）の種類。
/// 種類 2（`CPictureObject`）の `frame_style` bit 8 (`0x0100`) が立ち、
/// bit 20..23 が種類（0..=4）、bit 16..19 が向き（0..=15、22.5° 刻み）を表す（実機確認 #112）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PatternKind {
    Arrow1 = 0,
    Arrow2 = 1,
    Arrow3 = 2,
    Arrow4 = 3,
    Circle = 4,
}

impl PatternKind {
    pub const ALL: [Self; 5] = [
        Self::Arrow1,
        Self::Arrow2,
        Self::Arrow3,
        Self::Arrow4,
        Self::Circle,
    ];

    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Arrow2,
            2 => Self::Arrow3,
            3 => Self::Arrow4,
            4 => Self::Circle,
            _ => Self::Arrow1,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Arrow1 => "太矢印",
            Self::Arrow2 => "中矢印",
            Self::Arrow3 => "細矢印",
            Self::Arrow4 => "極細矢印",
            Self::Circle => "丸囲み",
        }
    }

    pub fn file_prefix(self) -> &'static str {
        match self {
            Self::Arrow1 => "arw1",
            Self::Arrow2 => "arw2",
            Self::Arrow3 => "arw3",
            Self::Arrow4 => "arw4",
            Self::Circle => "maru",
        }
    }
}

/// パターンオブジェクトを示す `PictureBody::frame_style` のビット（bit 8）
pub const PICTURE_PATTERN_FLAG: u32 = 0x0100;

/// CALSMASTER Ver.25 既定の PATTERN フォルダ（新規パターン作成時の `c4` 用）
const DEFAULT_PATTERN_DIR: &str =
    "C:\\Program Files (x86)\\DATT JAPAN Inc\\現場編集長 CALSMASTER Ver.25\\PATTERN\\";

impl PictureBody {
    /// パターンオブジェクト（矢印・丸囲み）か（`frame_style` の bit 8 が立ち、`path` が非空）
    pub fn is_pattern(&self) -> bool {
        (self.frame_style & PICTURE_PATTERN_FLAG) != 0 && !self.path.is_empty()
    }

    /// パターンの種類（`is_pattern()` が偽なら `None`）
    pub fn pattern_kind(&self) -> Option<PatternKind> {
        self.is_pattern()
            .then(|| PatternKind::from_u8(((self.frame_style >> 20) & 0x0f) as u8))
    }

    /// パターンの向き（0..=15、0 = 上向き、時計回りに 22.5° ずつ）
    pub fn pattern_dir(&self) -> u8 {
        ((self.frame_style >> 16) & 0x0f) as u8
    }

    /// 新しいパターンオブジェクトの本体を作る（実機 `E2E_112_pat1.TPL` と同じ既定値）
    pub fn new_pattern(kind: PatternKind, dir: u8, color: u32) -> Self {
        let mut body = Self {
            cc: 0xffff_ffff,
            d4: 256,
            d8: 256,
            border_color: color,
            ..Self::default()
        };
        body.set_pattern(kind, dir);
        body
    }

    /// パターンの種類・向きを更新し、`frame_style` / `path` / `c4` を同期する
    pub fn set_pattern(&mut self, kind: PatternKind, dir: u8) {
        let d = dir % 16;
        self.frame_style = (self.frame_style & !0x00ff_0000)
            | PICTURE_PATTERN_FLAG
            | ((d as u32) << 16)
            | ((kind as u32) << 20);
        let file = format!("{}_{}.bmp", kind.file_prefix(), d + 1);
        self.path = SjisString::from_str(&file);
        let cur_c4 = self.c4.to_string_lossy();
        let next_c4 = match cur_c4.rfind('\\') {
            Some(pos) => format!("{}{}", &cur_c4[..=pos], file),
            None => format!("{DEFAULT_PATTERN_DIR}{file}"),
        };
        self.c4 = SjisString::from_str(&next_c4);
    }

    pub fn shape(&self) -> PictureShape {
        match self.frame_style & 0xf {
            1 => PictureShape::Rounded,
            2 | 3 => PictureShape::Ellipse,
            _ => PictureShape::Rect,
        }
    }

    /// 形だけを変える（枠線の太さとそれより上のビットは保つ）
    pub fn set_shape(&mut self, shape: PictureShape) {
        self.frame_style = (self.frame_style & !0xf) | shape.bits();
    }

    pub fn border(&self) -> PictureBorder {
        match (self.frame_style >> 4) & 0xf {
            1 => PictureBorder::Thin,
            2 => PictureBorder::Medium,
            3 => PictureBorder::Thick,
            _ => PictureBorder::None,
        }
    }

    /// 枠線の太さだけを変える（形とそれより上のビットは保つ）
    pub fn set_border(&mut self, border: PictureBorder) {
        self.frame_style = (self.frame_style & !0xf0) | (border.bits() << 4);
    }
}

/// 文字項目（種類 3, CCaptionObject 0x407400 / 0x408610）
#[derive(Clone, Debug, PartialEq)]
pub struct CaptionBody {
    /// 表示する文字（項目名ラベルの文字）
    pub text: SjisString,
    pub face: [u8; 32],
    pub fmt: [u8; FMT_LEN],
    /// アルバム上の値（テンプレートでは "0"）
    pub value: SjisString,
    /// データベースの項目名（"写真タイトル" など）
    pub field: SjisString,
    /// +0x108: 0 = 写真情報（既定・是正前）, 1 = 是正後（#109）, -1 = 固定文字または工事情報（#18 / #110）
    pub t108: i32,
    /// +0x10c: 1 = 項目値（データを表示）, 0 = 項目名, -1 = 項目に結び付かない固定文字
    /// （実物 563 件で、-1 は 14 件すべて `field` が空・表示文字あり。実機でも固定文字として表示。#18 / #22）
    pub is_value: i32,
    /// +0x110: 枠線あり（0x408b30, 読み込み時 0..1 に丸める）
    pub border: i32,
    /// +0x114: 0..2（1/2 で枠を 0.05/0.1 内側へ, 0x408b30）
    pub border_inset: i32,
    /// +0x118 / +0x11c: 版 2 以上でのみ保存（枠線色, 太さ 0/1/2 = 0.1/0.3/0.7mm）
    pub border_style: Option<(u32, i32)>,
}

impl CaptionBody {
    pub fn new(text: &str, field: &str, is_value: bool, size_pt: u16) -> Self {
        Self {
            text: SjisString::from_str(text),
            face: string_to_fixed(DEFAULT_FACE),
            fmt: default_format(size_pt),
            value: SjisString::from_str("0"),
            field: SjisString::from_str(field),
            t108: 0,
            is_value: is_value as i32,
            border: 1,
            border_inset: 0,
            border_style: Some((0, 0)),
        }
    }

    /// 項目値（データを表示する枠）か。`0`（項目名）と `-1`（固定文字）は表示文字を描く側
    pub fn is_value_cell(&self) -> bool {
        self.is_value == 1
    }

    /// 項目が工事情報かどうかで `t108` を揃える（#110）。
    /// 工事情報は実機と同じ `-1`。写真情報（または空）は `-1` だったものだけ `0` に戻し、
    /// 固定文字（`is_value == -1`）や是正後（`t108 == 1`）の値は壊さない。
    pub fn sync_t108_for_field(&mut self, is_construction: bool) {
        if self.is_value == -1 {
            return;
        }
        if is_construction {
            self.t108 = -1;
        } else if self.t108 == -1 {
            self.t108 = 0;
        }
    }
}

/// 施工管理値（種類 5, CCMValueObject 0x40f8a0）。各項目の意味は実機の「施工管理値の貼り付け」
/// ダイアログを 1 か所ずつ変えて確定した（#18、`docs/MECHANICS.md` の「施工管理値」）
#[derive(Clone, Debug, PartialEq)]
pub struct CmValueBody {
    pub text: SjisString,
    /// 意味未確定。実物 41 件ではすべて 0。1 / 2 / 0xffffffff を書いても空のカードの見た目は変わらない
    pub c0: u32,
    /// 表示個数（1〜5。実物では 1〜5）
    pub count: u32,
    /// 設計値の文字色（COLORREF。既定 0xff0000 = 青）
    pub design_color: u32,
    /// 実測値の文字色（COLORREF。既定 0x0000ff = 赤）
    pub actual_color: u32,
    /// 枠線の色（COLORREF。既定 0 = 黒）
    pub border_color: u32,
    /// 項目名・値のフォント。項目名の色は書式の +0x1c、背景色は +0x28、背景色を付けるかは +0x07
    pub face: [u8; 32],
    pub fmt: [u8; FMT_LEN],
    /// 表示形式: 0 = 項目ごとに表示, 1 = 項目を横に並べる, 2 = 項目を縦に並べる
    pub layout: u32,
    /// 項目名表示: 0 = 項目名のみ, 1 = 記号のみ（見出しが「s1」になる。実機で確認）, 2 = 項目名[記号]
    pub name_style: u32,
    /// 枠を付ける（0 / 1）
    pub has_border: u32,
    /// 枠線の太さ: 0 = 細線, 1 = 中太線（実物にもある）, 2 = 太線
    pub border_weight: u32,
    /// 意味未確定。ダイアログに無く、実物 41 件ではすべて 0。1 / 2 を書いても空のカードの見た目は変わらない
    pub x144: u32,
    /// 版 11 以上（OBJ2）のときだけ保存される。
    /// +0x15c = 差を表示する（0 / 1）、+0x160 = 項目文字揃え（0 左 / 1 中央。2 以上は左のまま。右揃えは無い。実機で確認）、
    /// 続いて「差の入力」の行（各 68 バイト: u32 + 32 + 32。意味未確定）。
    /// 無いとき（OBJ1）は、差を表示しない・左揃えとして扱われる（実機）
    pub ext: Option<(u32, u32, Vec<[u8; 68]>)>,
}

/// 施工管理値の表示形式（`CmValueBody.layout`）。範囲外（3 以上）は `None` とし、
/// ユーザーが編集しない限り元の値を保持する（#74）
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CmValueLayout {
    PerItem,
    Horizontal,
    Vertical,
}

impl CmValueLayout {
    pub const ALL: [Self; 3] = [Self::PerItem, Self::Horizontal, Self::Vertical];

    pub fn label(self) -> &'static str {
        match self {
            Self::PerItem => "項目ごとに表示",
            Self::Horizontal => "横に並べる",
            Self::Vertical => "縦に並べる",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::PerItem => "項目ごと",
            Self::Horizontal => "横",
            Self::Vertical => "縦",
        }
    }

    pub fn code(self) -> u32 {
        match self {
            Self::PerItem => 0,
            Self::Horizontal => 1,
            Self::Vertical => 2,
        }
    }

    pub fn from_code(code: u32) -> Option<Self> {
        match code {
            0 => Some(Self::PerItem),
            1 => Some(Self::Horizontal),
            2 => Some(Self::Vertical),
            _ => None,
        }
    }
}

/// 施工管理値の項目名表示（`CmValueBody.name_style`）。範囲外（3 以上）は `None` とし、
/// ユーザーが編集しない限り元の値を保持する
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CmValueNameStyle {
    NameOnly,
    SymbolOnly,
    NameAndSymbol,
}

impl CmValueNameStyle {
    pub const ALL: [Self; 3] = [Self::NameOnly, Self::SymbolOnly, Self::NameAndSymbol];

    pub fn label(self) -> &'static str {
        match self {
            Self::NameOnly => "項目名のみ",
            Self::SymbolOnly => "記号のみ",
            Self::NameAndSymbol => "項目名[記号]",
        }
    }

    pub fn code(self) -> u32 {
        match self {
            Self::NameOnly => 0,
            Self::SymbolOnly => 1,
            Self::NameAndSymbol => 2,
        }
    }

    pub fn from_code(code: u32) -> Option<Self> {
        match code {
            0 => Some(Self::NameOnly),
            1 => Some(Self::SymbolOnly),
            2 => Some(Self::NameAndSymbol),
            _ => None,
        }
    }
}

/// 施工管理値の既定色（COLORREF = 0x00BBGGRR。本体既定: 設計=青, 実測=赤）
pub const CM_DEFAULT_DESIGN_COLOR: u32 = 0x00ff_0000;
pub const CM_DEFAULT_ACTUAL_COLOR: u32 = 0x0000_00ff;

impl Default for CmValueBody {
    fn default() -> Self {
        Self {
            text: SjisString::from_str("0"),
            c0: 0,
            count: 3,
            design_color: CM_DEFAULT_DESIGN_COLOR,
            actual_color: CM_DEFAULT_ACTUAL_COLOR,
            border_color: 0,
            face: string_to_fixed(DEFAULT_FACE),
            fmt: default_format(10),
            layout: CmValueLayout::Horizontal.code(),
            name_style: CmValueNameStyle::NameAndSymbol.code(),
            has_border: 1,
            border_weight: 0,
            x144: 0,
            ext: Some((0, 0, Vec::new())),
        }
    }
}

impl CmValueBody {
    pub fn layout_kind(&self) -> Option<CmValueLayout> {
        CmValueLayout::from_code(self.layout)
    }

    pub fn set_layout_kind(&mut self, layout: CmValueLayout) {
        self.layout = layout.code();
    }

    pub fn name_style_kind(&self) -> Option<CmValueNameStyle> {
        CmValueNameStyle::from_code(self.name_style)
    }

    pub fn set_name_style_kind(&mut self, style: CmValueNameStyle) {
        self.name_style = style.code();
    }

    /// 差を表示するか（OBJ1 のときは false 扱い）
    pub fn show_diff(&self) -> bool {
        self.ext.as_ref().is_some_and(|(d, _, _)| *d != 0)
    }

    /// 項目文字揃えが中央か（0 = 左, 1 = 中央。2 以上も本体は左扱い）
    pub fn align_center(&self) -> bool {
        self.ext.as_ref().is_some_and(|(_, a, _)| *a == 1)
    }

    pub fn set_show_diff(&mut self, show: bool) {
        let ext = self.ext.get_or_insert_with(|| (0, 0, Vec::new()));
        ext.0 = show as u32;
    }

    pub fn set_align_center(&mut self, center: bool) {
        let ext = self.ext.get_or_insert_with(|| (0, 0, Vec::new()));
        ext.1 = center as u32;
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Body {
    Picture(PictureBody),
    Caption(CaptionBody),
    CmValue(CmValueBody),
    Draft(DraftBody),
    /// 種類 7（`CDrawRect`: 四角・角丸・楕円・直線・矢印）および種類 8（`CDrawPattern`: 雲マーク）
    Shape(super::shape::ShapeBody),
    /// 種類 9（`CDrawPoly`: 多角形）
    Poly(super::shape::PolyBody),
    /// 種類 4（`CDrawObject`）。本体 UI からの作成経路・バイト意味が未確定のため、
    /// 読み込んだ本体のバイト列をそのまま保持して書き戻す。
    Passthrough(Vec<u8>),
}

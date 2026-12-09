//! 開いているテンプレート（文書）と、その編集操作・ファイル操作。画面に依存しない。

use crate::tpl::{
    self, Body, CaptionBody, EXPINF_TEXT, Header, KIND_CAPTION, Object, PictureBody, SjisString,
    Template,
};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// 連続する 2 行以上の「項目名＋項目値」ペアで構成される表組の情報
#[derive(Clone, Debug, PartialEq)]
pub struct TableRegion {
    /// 上から順に並んだ `(項目名idx, 項目値idx)`
    pub rows: Vec<(usize, usize)>,
    /// 表組全体の外接矩形 `[x0, y0, x1, y1]`（インチ）
    pub rect: [f64; 4],
    /// 各行の項目名
    pub fields: Vec<String>,
    /// 項目名列の幅の割合（%）。列境界ドラッグで編集範囲（10..=60）の外にもなり得るので丸めない
    pub label_pct: u32,
    /// 検出の起点にした部品。列の境界が行ごとにわずかにずれていると、起点によって `label_pct` が変わるので、
    /// 反映前に同じ起点から検出し直して、開いた後に文書が変わっていないかを確かめる
    pub seed: usize,
}

impl TableRegion {
    /// 編集の初期値。各行は元の行（`rows` の添字）を持つ
    pub fn edit_rows(&self) -> Vec<TableRow> {
        self.fields
            .iter()
            .enumerate()
            .map(|(k, f)| TableRow {
                field: f.clone(),
                origin: Some(k),
            })
            .collect()
    }
}

/// 表組の 1 行の指定。`origin` は編集元の表組での行（`TableRegion::rows` の添字）で、新しい行は `None`
#[derive(Clone, Debug, PartialEq)]
pub struct TableRow {
    pub field: String,
    pub origin: Option<usize>,
}

impl TableRow {
    pub fn new(field: impl Into<String>) -> Self {
        Self {
            field: field.into(),
            origin: None,
        }
    }
}

/// `fields` の並びの行を作る。同じ項目を持つ `previous` の行の元（`origin`）を、上から順に 1 回ずつ引き継ぐ
pub fn rows_for_fields(fields: &[&str], previous: &[TableRow]) -> Vec<TableRow> {
    let mut used = vec![false; previous.len()];
    fields
        .iter()
        .map(|&f| {
            let origin = previous.iter().enumerate().find_map(|(k, r)| {
                (!used[k] && r.origin.is_some() && r.field == f).then(|| {
                    used[k] = true;
                    r.origin
                })
            });
            TableRow {
                field: f.to_string(),
                origin: origin.flatten(),
            }
        })
        .collect()
}

/// 「項目名の一括変更」モーダルの 1 行（同じ `field` を持つ項目名セルの集約）
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BulkLabelRow {
    /// データベースの項目名（`CaptionBody::field`）
    pub field: String,
    /// この項目に対応する項目名セルの個数
    pub count: usize,
    /// 変更前の表示文字（全セルで一致していれば `Some`、混在していれば `None`）
    pub initial: Option<String>,
    /// 編集中の表示文字（混在時の初期値は空文字列）
    pub text: String,
    /// ユーザーがこの行を編集（または既定に戻す操作）したか
    pub edited: bool,
}

impl BulkLabelRow {
    /// この行に未適用の変更があるか
    pub fn has_change(&self) -> bool {
        self.edited && self.initial.as_deref() != Some(self.text.as_str())
    }
}

/// 位置の比べ方の許容（インチ。0.025 mm）。端がぴったり接するだけなら、重なりとは見ない
const ROW_BELOW_EPS: f64 = 0.001;

/// 本体のサンプルで使われている項目名（データベースの写真情報項目）
pub const KNOWN_FIELDS: &[&str] = &[
    "写真タイトル",
    "撮影箇所",
    "撮影年月日",
    "工種",
    "種別",
    "細別",
    "請負者説明文",
    "施工管理値",
    "(自由入力1)",
    "撮影情報予備",
    "撮影情報予備1",
    "工種区分予備1",
    "工種区分予備2",
    "写真ファイル日本語名",
    "写真-大分類",
    "写真区分",
];

/// 本体の「オブジェクト → 工事情報の追加…」で選べる工事情報の項目名（CALSMASTER Ver.25 `dobokuR05.xml` の `工事情報1` 準拠）
pub const CONSTRUCTION_FIELDS: &[&str] = &[
    "工事名称",
    "発注年度",
    "工事番号",
    "工事実績システム登録番号",
    "工事分野",
    "工事業種",
    "工種1",
    "工法型式1",
    "工種2",
    "工法型式2",
    "工種3",
    "工法型式3",
    "工種4",
    "工法型式4",
    "工種5",
    "工法型式5",
    "住所コード1",
    "住所1",
    "住所コード2",
    "住所2",
    "住所コード3",
    "住所3",
    "住所コード4",
    "住所4",
    "住所コード5",
    "住所5",
    "工期開始日",
    "工期終了日",
    "工事内容",
    "ICON対象",
    "BIMCIM対象",
    "測地系",
    "西側境界座標経度",
    "東側境界座標経度",
    "北側境界座標緯度",
    "南側境界座標緯度",
    "発注者-大分類",
    "発注者-中分類",
    "発注者-小分類",
    "発注者コード",
    "工事担当課",
    "受注者名",
    "受注者コード",
    "予備1",
    "予備2",
    "予備3",
];

/// 既知の工事情報項目か
pub fn is_construction_field(field: &str) -> bool {
    CONSTRUCTION_FIELDS.contains(&field)
}

/// 表組の行の標準の並び（実物のテンプレートの並びに合わせる）。「下に行を追加」で、次の項目をこの順で当てる。
/// 最後の項目と、ここに無い項目は、同じ項目のまま（あとで選び直す）
pub const ROW_ORDER: &[&str] = &[
    "工種",
    "種別",
    "細別",
    "写真タイトル",
    "撮影箇所",
    "撮影年月日",
    "請負者説明文",
];

/// 表組のプリセット（実物 96 件の項目値の並びで、よくある物）。名前と、上から並べる項目
pub const TABLE_PRESETS: &[(&str, &[&str])] = &[
    (
        "標準 6 行（工種・種別・細別・写真タイトル・撮影箇所・撮影年月日）",
        &[
            "工種",
            "種別",
            "細別",
            "写真タイトル",
            "撮影箇所",
            "撮影年月日",
        ],
    ),
    (
        "写真タイトルから始まる 6 行",
        &[
            "写真タイトル",
            "工種",
            "種別",
            "細別",
            "撮影箇所",
            "撮影年月日",
        ],
    ),
    (
        "工種・種別・写真タイトル",
        &["工種", "種別", "写真タイトル"],
    ),
    (
        "種別・撮影箇所・写真タイトル",
        &["種別", "撮影箇所", "写真タイトル"],
    ),
    (
        "工種・撮影箇所・写真タイトル",
        &["工種", "撮影箇所", "写真タイトル"],
    ),
    (
        "旧様式 3 行（写真タイトル・撮影年月日・撮影箇所）",
        &["写真タイトル", "撮影年月日", "撮影箇所"],
    ),
    (
        "旧様式 4 行（…・請負者説明文）",
        &["写真タイトル", "撮影年月日", "撮影箇所", "請負者説明文"],
    ),
];

/// 表組で、この項目の次の行に当てる項目
pub fn next_row_field(field: &str) -> &str {
    match ROW_ORDER.iter().position(|f| *f == field) {
        Some(i) if i + 1 < ROW_ORDER.len() => ROW_ORDER[i + 1],
        _ => field,
    }
}

/// 項目名（固定の文字）で「対応する項目」を変えたとき、表示する文字も連動してよいか。
/// 空・変更前の項目名と一致・既知の項目名のいずれかであれば連動し、自由記入は保護する。
pub fn label_text_follows_field(prev_text: &str, prev_field: &str) -> bool {
    prev_text.is_empty()
        || prev_text == prev_field
        || KNOWN_FIELDS.contains(&prev_text)
        || is_construction_field(prev_text)
}

/// テンプレート名に使えない文字（本体の「テンプレート名に使用できない文字が含まれています」）
pub const INVALID_NAME_CHARS: &[char] = &['\\', '/', ':', '*', '?', '"', '<', '>', '|'];

pub fn validate_name(name: &str) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("テンプレート名を入力してください。".into());
    }
    if name
        .chars()
        .any(|c| INVALID_NAME_CHARS.contains(&c) || c.is_control())
    {
        return Err(
            "テンプレート名に使用できない文字（\\ / : * ? \" < > |）が含まれています。".into(),
        );
    }
    if tpl::sjis_unmappable(name) {
        return Err("テンプレート名に本体で扱えない文字が含まれています。".into());
    }
    if name.chars().count() > 100 {
        return Err("テンプレート名が長すぎます。".into());
    }
    Ok(())
}

#[derive(Clone)]
struct Snapshot {
    template: Template,
    selection: BTreeSet<usize>,
}

/// 文字の大きさの変更に、セルの高さを追従させる計画（`Document::plan_font_size`）
#[derive(Debug)]
pub struct FontSizePlan {
    /// 変える部品（高さを変える文字項目と、押し下げる部品）と、その新しい矩形
    rects: Vec<(usize, [f64; 4])>,
}

/// 部品の一覧の 1 項目。`Row` は、同じ行に並ぶ文字項目（項目名・項目値など。左→右、2 つ以上）
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LayerEntry {
    Part(usize),
    Row(Vec<usize>),
}

impl LayerEntry {
    /// 項目に含まれる部品の番号
    pub fn members(&self) -> Vec<usize> {
        match self {
            Self::Part(i) => vec![*i],
            Self::Row(r) => r.clone(),
        }
    }
}

/// クリックの修飾キー（`toggle` は Ctrl（Mac は Cmd））
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ClickMods {
    pub shift: bool,
    pub toggle: bool,
}

pub struct Document {
    pub template: Template,
    pub name: String,
    pub path: Option<PathBuf>,
    pub dirty: bool,
    pub selection: BTreeSet<usize>,
    /// 一覧・画面の Shift+クリックで、範囲選択の始まりになる部品。選択に含まれているときだけ有効で、部品の番号が
    /// ずれる操作（削除・重ね順の変更・元に戻す・やり直し）で消す
    anchor: Option<usize>,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    /// 同じ操作の連続（入力欄の打鍵など）を 1 回の「元に戻す」にまとめる印
    coalesce: Option<String>,
    /// 操作が受け付けられなかった理由。画面が取り出して知らせる（元に戻す対象ではない）
    pub notice: Option<String>,
}

impl Document {
    pub fn new(template: Template, name: impl Into<String>, path: Option<PathBuf>) -> Self {
        Self {
            template,
            name: name.into(),
            path,
            dirty: false,
            selection: BTreeSet::new(),
            anchor: None,
            undo: Vec::new(),
            redo: Vec::new(),
            coalesce: None,
            notice: None,
        }
    }

    pub fn open(path: &Path) -> Result<Self, String> {
        let data =
            std::fs::read(path).map_err(|e| format!("{} を読めません: {e}", path.display()))?;
        let template = Template::parse(&data)
            .map_err(|e| format!("{} はテンプレートとして読めません（{e}）", path.display()))?;
        let name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        Ok(Self::new(template, name, Some(path.to_path_buf())))
    }

    /// 変更の前に呼ぶ。`key` が直前と同じなら新しい段を作らない（None は常に新しい段）
    pub fn checkpoint(&mut self, key: Option<&str>) {
        if let (Some(k), Some(prev)) = (key, &self.coalesce)
            && k == prev
        {
            self.dirty = true;
            return;
        }
        self.coalesce = key.map(str::to_owned);
        self.undo.push(Snapshot {
            template: self.template.clone(),
            selection: self.selection.clone(),
        });
        if self.undo.len() > 200 {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.dirty = true;
    }

    pub fn end_coalesce(&mut self) {
        self.coalesce = None;
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) {
        if let Some(s) = self.undo.pop() {
            self.redo.push(Snapshot {
                template: self.template.clone(),
                selection: self.selection.clone(),
            });
            self.template = s.template;
            self.selection = s.selection;
            self.anchor = None;
            self.dirty = true;
            self.coalesce = None;
        }
    }

    pub fn redo(&mut self) {
        if let Some(s) = self.redo.pop() {
            self.undo.push(Snapshot {
                template: self.template.clone(),
                selection: self.selection.clone(),
            });
            self.template = s.template;
            self.selection = s.selection;
            self.anchor = None;
            self.dirty = true;
            self.coalesce = None;
        }
    }

    pub fn save_to(&mut self, path: &Path) -> Result<(), String> {
        let bytes = self.template.to_bytes();
        // 書き戻した内容が読めることを確かめてから保存する
        Template::parse(&bytes).map_err(|e| format!("保存する内容の確認に失敗しました（{e}）"))?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)
                .map_err(|e| format!("{} を作れません: {e}", dir.display()))?;
        }
        std::fs::write(path, &bytes)
            .map_err(|e| format!("{} に保存できません: {e}", path.display()))?;
        self.path = Some(path.to_path_buf());
        if let Some(stem) = path.file_stem() {
            self.name = stem.to_string_lossy().into_owned();
        }
        self.dirty = false;
        self.coalesce = None;
        Ok(())
    }

    // ----- 選択 -----

    pub fn editable(&self, i: usize) -> bool {
        self.template
            .objects
            .get(i)
            .is_some_and(|o| !o.is_passthrough())
    }

    pub fn selected_editable(&self) -> Vec<usize> {
        self.selection
            .iter()
            .copied()
            .filter(|&i| self.editable(i))
            .collect()
    }

    pub fn select_all(&mut self) {
        self.selection = (0..self.template.objects.len()).collect();
    }

    /// 部品の一覧に出す並び（位置順: 上→下、左→右）。同じ行に並ぶ文字項目（項目名・項目値）は、1 つの `Row` にまとめる
    pub fn layer_entries(&self) -> Vec<LayerEntry> {
        let objs = &self.template.objects;
        let key = |i: usize| {
            let n = objs[i].normalized();
            // 上端は 0.001 in（0.025 mm）で丸めて、同じ行の少しのずれを同じとみなす
            ((n[1] * 1000.0).round() as i64, n[0])
        };
        let mut order: Vec<usize> = (0..objs.len()).collect();
        order.sort_by(|&p, &q| {
            let (kp, kq) = (key(p), key(q));
            kp.0.cmp(&kq.0).then(kp.1.total_cmp(&kq.1))
        });
        let mut taken = vec![false; objs.len()];
        let mut out = Vec::new();
        for i in order {
            if taken[i] {
                continue;
            }
            if !matches!(objs[i].body, Body::Caption(_)) {
                taken[i] = true;
                out.push(LayerEntry::Part(i));
                continue;
            }
            // row_of は、起点の高さの帯で判定するので、起点によって結果が変わる（高さの違う隣り合う枠）。
            // すでに出した部品は入れず、どの部品も 1 つの項目だけに属するようにする
            let mut row = self.row_of(i);
            row.retain(|&j| !taken[j]);
            row.sort_by(|&p, &q| objs[p].normalized()[0].total_cmp(&objs[q].normalized()[0]));
            for &j in &row {
                taken[j] = true;
            }
            out.push(if let [one] = row[..] {
                LayerEntry::Part(one)
            } else {
                LayerEntry::Row(row)
            });
        }
        out
    }

    /// 一覧・画面の共通の、クリックによる選択。`members` は、クリックで選ぶ部品（一覧の行なら、行の部品すべて。先頭が起点）。
    /// `span(起点)` は、起点から `members` までの範囲の部品を返す（一覧は並びで、画面は矩形で数える）。起点を範囲に使えないときは `None`。
    /// - 修飾なし: `members` だけを選び、起点にする。
    /// - Ctrl: `members` を選択に加える（すべて選ばれているときは外す）。起点にする。
    /// - Shift: 起点から `members` までの範囲を選ぶ（起点は動かさない）。Ctrl+Shift は、範囲を選択に加える。
    ///
    /// 起点がない・選択から外れている・範囲に使えないときの Shift は、Shift なしと同じに扱う
    pub fn click_select_by(
        &mut self,
        members: &[usize],
        mods: ClickMods,
        span: impl FnOnce(usize) -> Option<Vec<usize>>,
    ) {
        let Some(&first) = members.first() else {
            return;
        };
        let range = self
            .anchor
            .filter(|a| self.selection.contains(a))
            .and_then(span)
            .filter(|_| mods.shift);
        if let Some(range) = range {
            if mods.toggle {
                self.selection.extend(range);
            } else {
                self.selection = range.into_iter().collect();
            }
            return;
        }
        if mods.toggle {
            if members.iter().all(|m| self.selection.contains(m)) {
                for m in members {
                    self.selection.remove(m);
                }
            } else {
                self.selection.extend(members.iter().copied());
            }
        } else {
            self.selection = members.iter().copied().collect();
        }
        self.anchor = Some(first);
    }

    /// 一覧の、クリックによる選択。`groups` は、一覧に出ている並び（各行の部品。範囲選択は、行を単位に数える）
    pub fn click_select_groups(
        &mut self,
        members: &[usize],
        mods: ClickMods,
        groups: &[Vec<usize>],
    ) {
        let Some(&first) = members.first() else {
            return;
        };
        let Some(at) = groups.iter().position(|g| g.contains(&first)) else {
            return;
        };
        self.click_select_by(members, mods, |anchor| {
            let from = groups.iter().position(|g| g.contains(&anchor))?;
            Some(
                groups[from.min(at)..=from.max(at)]
                    .iter()
                    .flatten()
                    .copied()
                    .collect(),
            )
        });
    }

    /// 範囲選択の起点を、`i` にする（ドラッグで部品を選び直したときなど）
    pub fn set_anchor(&mut self, i: usize) {
        self.anchor = Some(i);
    }

    // ----- 追加・削除 -----

    /// 既存の同じ役割の物から本体（書式や未解明の値）を引き継いで新しい物を作る
    pub fn add_picture(&mut self, rect: [f64; 4]) -> usize {
        self.checkpoint(None);
        let body = self
            .template
            .objects
            .iter()
            .find_map(|o| match &o.body {
                Body::Picture(p) if o.tag_version == 1 && !p.is_pattern() => Some(p.clone()),
                _ => None,
            })
            .unwrap_or_default();
        let body = PictureBody {
            guid: SjisString::default(),
            path: SjisString::default(),
            ..body
        };
        self.push(Object::new(Body::Picture(body), rect))
    }

    pub fn add_caption(
        &mut self,
        text: &str,
        field: &str,
        is_value: bool,
        rect: [f64; 4],
    ) -> usize {
        self.checkpoint(None);
        self.push_caption(text, field, is_value, rect)
    }

    /// 参考図の枠を追加する（本体が写真に結び付けた参考図を書き出すときと同じ既定値）
    pub fn add_draft(&mut self, rect: [f64; 4]) -> usize {
        self.checkpoint(None);
        self.push(Object::new(Body::Draft(tpl::DraftBody::default()), rect))
    }

    pub fn add_cm_value(&mut self, rect: [f64; 4]) -> usize {
        self.checkpoint(None);
        let obj = Object::new(Body::CmValue(tpl::CmValueBody::default()), rect);
        self.template.objects.push(obj);
        let idx = self.template.objects.len() - 1;
        self.selection = [idx].into();
        idx
    }

    /// 図形（種類 7・8・9）を追加する（#112）
    pub fn add_shape(&mut self, shape: tpl::ShapeKind, rect: [f64; 4]) -> usize {
        self.checkpoint(None);
        let body = if shape == tpl::ShapeKind::Polygon {
            Body::Poly(tpl::PolyBody::triangle_in(rect))
        } else {
            Body::Shape(tpl::ShapeBody::new(shape))
        };
        self.push(Object::new(body, rect))
    }

    /// パターン（種類 2 のパターンオブジェクト、#112）を追加する
    pub fn add_pattern(
        &mut self,
        kind: tpl::PatternKind,
        dir: u8,
        color: u32,
        rect: [f64; 4],
    ) -> usize {
        self.checkpoint(None);
        self.push(Object::new(
            Body::Picture(PictureBody::new_pattern(kind, dir, color)),
            rect,
        ))
    }

    /// 「元に戻す」の段を積まずに文字項目を追加する（複数の部品を 1 段にまとめる呼び出し元が、先に 1 回だけ積む）
    fn push_caption(&mut self, text: &str, field: &str, is_value: bool, rect: [f64; 4]) -> usize {
        let template_caption = self.template.objects.iter().find_map(|o| match &o.body {
            Body::Caption(c) if c.is_value == is_value as i32 && o.tag_version == 2 => {
                Some(c.clone())
            }
            _ => None,
        });
        let mut body = match template_caption {
            Some(c) => CaptionBody {
                text: SjisString::from_str(text),
                field: SjisString::from_str(field),
                value: SjisString::from_str("0"),
                ..c
            },
            None => CaptionBody::new(text, field, is_value, 12),
        };
        body.sync_t108_for_field(is_construction_field(field));
        let link = self.default_link();
        let i = self.push(Object::new(Body::Caption(body), rect));
        self.template.objects[i].link = link;
        i
    }

    /// 項目名と項目値を 1 行ぶん並べて追加する（サンプルの「表組」と同じ形）。「元に戻す」1 回で行ごと戻る
    pub fn add_field_row(
        &mut self,
        field: &str,
        origin: (f64, f64),
        label_w: f64,
        value_w: f64,
        h: f64,
    ) -> (usize, usize) {
        self.checkpoint(None);
        self.push_field_row(field, origin, label_w, value_w, h)
    }

    /// `fields` を上から 1 行ずつ、`rect`（x0, y0, x1, y1）を行数で等分して並べる表組。
    /// 項目名の列は幅の `label_ratio`。足した部品がぜんぶ選ばれ、「元に戻す」は 1 回で表ごと戻る。項目が無ければ何もしない
    pub fn add_field_table(&mut self, fields: &[String], rect: [f64; 4], label_ratio: f64) {
        if fields.is_empty() {
            return;
        }
        let [x0, y0, x1, y1] = rect;
        let (w, h) = (x1 - x0, (y1 - y0) / fields.len() as f64);
        self.checkpoint(None);
        let start = self.template.objects.len();
        for (k, f) in fields.iter().enumerate() {
            self.push_field_row(
                f,
                (x0, y0 + k as f64 * h),
                w * label_ratio,
                w * (1.0 - label_ratio),
                h,
            );
        }
        self.selection = (start..self.template.objects.len()).collect();
    }

    /// 「項目名の一括変更」用の行一覧を作る。
    /// 対象は `is_value == 0` かつ `field` が非空の項目名セルのみ（項目値・固定文字・自由文字は対象外）。
    pub fn bulk_label_rows(&self) -> Vec<BulkLabelRow> {
        let mut rows: Vec<BulkLabelRow> = Vec::new();
        for o in &self.template.objects {
            let Body::Caption(c) = &o.body else {
                continue;
            };
            if c.is_value != 0 || c.field.is_empty() {
                continue;
            }
            let field = c.field.to_string_lossy();
            let text = c.text.to_string_lossy();
            if let Some(row) = rows.iter_mut().find(|r| r.field == field) {
                row.count += 1;
                if row.initial.as_deref() != Some(text.as_str()) {
                    row.initial = None;
                    row.text.clear();
                }
            } else {
                rows.push(BulkLabelRow {
                    field,
                    count: 1,
                    initial: Some(text.clone()),
                    text,
                    edited: false,
                });
            }
        }
        rows
    }

    /// 「項目名の一括変更」を反映する。
    /// `edited == true` の行について、実際に表示文字が変わる項目名セルだけを 1 回の Undo 段で更新する。
    /// 未変更セルの CP932 バイト列は書き換えない。更新したセル数を返す。
    pub fn apply_bulk_label_rename(&mut self, rows: &[BulkLabelRow]) -> usize {
        let targets: std::collections::HashMap<&str, &str> = rows
            .iter()
            .filter(|r| r.has_change())
            .map(|r| (r.field.as_str(), r.text.as_str()))
            .collect();
        if targets.is_empty() {
            return 0;
        }
        let changes: Vec<(usize, &str)> = self
            .template
            .objects
            .iter()
            .enumerate()
            .filter_map(|(i, o)| {
                let Body::Caption(c) = &o.body else {
                    return None;
                };
                if c.is_value != 0 || c.field.is_empty() {
                    return None;
                }
                let field = c.field.to_string_lossy();
                let &new_text = targets.get(field.as_str())?;
                if c.text.to_string_lossy() == new_text {
                    return None;
                }
                Some((i, new_text))
            })
            .collect();
        if changes.is_empty() {
            return 0;
        }
        self.checkpoint(None);
        for (i, new_text) in &changes {
            if let Body::Caption(c) = &mut self.template.objects[*i].body {
                c.text = SjisString::from_str(new_text);
            }
        }
        changes.len()
    }

    /// `target_idx` が 2 行以上連続する表組（項目名＋項目値ペアの連続行）の一部であれば、その範囲と構成を返す。
    pub fn table_region_at(&self, target_idx: usize) -> Option<TableRegion> {
        let gap_tol = 1.0 / tpl::MM_PER_INCH;
        let x_tol = 1.0 / tpl::MM_PER_INCH;
        let edge_tol = 2.0 / tpl::MM_PER_INCH;
        let row_gap = 2.0 / tpl::MM_PER_INCH;

        let captions: Vec<(usize, [f64; 4], bool, &[u8])> = self
            .template
            .objects
            .iter()
            .enumerate()
            .filter_map(|(i, o)| match &o.body {
                Body::Caption(c) => {
                    Some((i, o.normalized(), c.is_value_cell(), c.field.0.as_slice()))
                }
                _ => None,
            })
            .collect();

        let mut pairs: Vec<(usize, usize, [f64; 4], f64, String)> = Vec::new();
        // 組になれる項目値が 2 つ以上ある（重なったセルがある）項目名。行を一意に決められない
        let mut ambiguous_labels = BTreeSet::new();
        for &(li, lr, l_is_val, l_field) in &captions {
            if l_is_val || l_field.is_empty() {
                continue;
            }
            let lc = (lr[1] + lr[3]) / 2.0;
            let mut best: Option<(usize, [f64; 4], f64)> = None;
            let mut candidates = 0;
            for &(ri, rr, r_is_val, r_field) in &captions {
                if ri == li || !r_is_val || r_field != l_field {
                    continue;
                }
                let rc = (rr[1] + rr[3]) / 2.0;
                if rc < lr[1] || rc > lr[3] || lc < rr[1] || lc > rr[3] {
                    continue;
                }
                let gap = (rr[0] - lr[2]).abs();
                if rr[0] >= lr[0] && gap <= gap_tol {
                    candidates += 1;
                    if best.is_none_or(|b| gap < b.2) {
                        best = Some((ri, rr, gap));
                    }
                }
            }
            if candidates > 1 {
                ambiguous_labels.insert(li);
            }
            if let Some((ri, rr, _)) = best {
                let row_rect = [
                    lr[0].min(rr[0]),
                    lr[1].min(rr[1]),
                    lr[2].max(rr[2]),
                    lr[3].max(rr[3]),
                ];
                let divider_x = (lr[2] + rr[0]) / 2.0;
                let Body::Caption(c) = &self.template.objects[li].body else {
                    continue;
                };
                pairs.push((li, ri, row_rect, divider_x, c.field.to_string_lossy()));
            }
        }

        // 1 つの項目値に 2 つ以上の項目名が付く（重なったセルがある）と、行を一意に決められない
        let mut value_users: std::collections::HashMap<usize, usize> =
            std::collections::HashMap::new();
        for &(_, r, _, _, _) in &pairs {
            *value_users.entry(r).or_default() += 1;
        }

        let seed = pairs
            .iter()
            .find(|&&(l, r, _, _, _)| l == target_idx || r == target_idx)?
            .clone();

        let mut aligned: Vec<(usize, usize, [f64; 4], f64, String)> = pairs
            .into_iter()
            .filter(|(_, _, rr, div_x, _)| {
                (*div_x - seed.3).abs() <= x_tol
                    && (rr[0] - seed.2[0]).abs() <= edge_tol
                    && (rr[2] - seed.2[2]).abs() <= edge_tol
            })
            .collect();
        aligned.sort_by(|a, b| a.2[1].total_cmp(&b.2[1]));

        let seed_pos = aligned
            .iter()
            .position(|(l, r, _, _, _)| *l == seed.0 && *r == seed.1)?;
        // 上下の行の隙間。負なら縦に重なっていて、どちらが上の行か決められない
        let gap = |upper: usize, lower: usize| aligned[lower].2[1] - aligned[upper].2[3];
        let mut start = seed_pos;
        while start > 0 && gap(start - 1, start) <= row_gap {
            if gap(start - 1, start) < -ROW_BELOW_EPS {
                return None;
            }
            start -= 1;
        }
        let mut end = seed_pos;
        while end + 1 < aligned.len() && gap(end, end + 1) <= row_gap {
            if gap(end, end + 1) < -ROW_BELOW_EPS {
                return None;
            }
            end += 1;
        }
        let group = &aligned[start..=end];
        if group.len() < 2
            || group
                .iter()
                .any(|(l, r, _, _, _)| value_users[r] > 1 || ambiguous_labels.contains(l))
        {
            return None;
        }

        let mut x0 = f64::INFINITY;
        let mut y0 = f64::INFINITY;
        let mut x1 = f64::NEG_INFINITY;
        let mut y1 = f64::NEG_INFINITY;
        let mut rows = Vec::with_capacity(group.len());
        let mut fields = Vec::with_capacity(group.len());
        for (l, r, rr, _, field) in group {
            x0 = x0.min(rr[0]);
            y0 = y0.min(rr[1]);
            x1 = x1.max(rr[2]);
            y1 = y1.max(rr[3]);
            rows.push((*l, *r));
            fields.push(field.clone());
        }
        let w = (x1 - x0).max(1e-9);
        let pct = (((seed.3 - x0) / w) * 100.0).round().clamp(1.0, 99.0) as u32;
        Some(TableRegion {
            rows,
            rect: [x0, y0, x1, y1],
            fields,
            label_pct: pct,
            seed: target_idx,
        })
    }

    /// 既存の表組（`region`）を `rows` の並びに置き換える（Undo 1 回）。
    ///
    /// - 元の行（`origin`）を持つ行は、その部品の書式・自由見出し・重ね順をそのまま引き継ぐ。
    ///   項目を変えた行は、見出しが自由記入でなければ見出しも新しい項目名にする。
    /// - 新しい行は先頭行の書式を写し、残った表組の部品のうち最も前面のもののすぐ前に置く。
    /// - `label_ratio` が `None`（列幅を編集していない）なら、各セルの左右の位置を保つ。
    /// - 行の構成も順序も変わらなければ、各セルの上下の位置も保つ。
    ///
    /// `region` が今の文書の表組と一致しない（開いた後に文書が変わった）ときは何もせず `false`。
    pub fn replace_table_region(
        &mut self,
        region: &TableRegion,
        rows: &[TableRow],
        label_ratio: Option<f64>,
    ) -> bool {
        let Some(&(first_l, first_r)) = region.rows.first() else {
            return false;
        };
        if rows.is_empty() || self.table_region_at(region.seed).as_ref() != Some(region) {
            return false;
        }

        let n_old = region.rows.len();
        let mut used = vec![false; n_old];
        let origins: Vec<Option<usize>> = rows
            .iter()
            .map(|row| {
                let o = row.origin.filter(|&o| o < n_old && !used[o])?;
                used[o] = true;
                Some(o)
            })
            .collect();
        let keep_y = rows.len() == n_old && origins.iter().enumerate().all(|(k, &o)| o == Some(k));

        let rect_of = |i: usize| self.template.objects[i].normalized();
        let [x0, y0, x1, y1] = region.rect;
        let row_h = (y1 - y0) / rows.len() as f64;
        let mut placed: Vec<(Option<usize>, Object, Object)> = Vec::with_capacity(rows.len());
        for (k, (row, &origin)) in rows.iter().zip(&origins).enumerate() {
            let (src_l, src_r) = origin.map_or((first_l, first_r), |o| region.rows[o]);
            let (lr, rr) = (rect_of(src_l), rect_of(src_r));
            let mut l_obj = self.template.objects[src_l].clone();
            let mut r_obj = self.template.objects[src_r].clone();
            // 項目を変えていない既存の行は、項目のバイト列を書き直さない（CP932 の再エンコードで元のバイト列が変わり得る）
            let field_changed = origin.is_none_or(|o| region.fields[o] != row.field);
            if let Body::Caption(c) = &mut l_obj.body {
                if origin.is_none()
                    || (field_changed
                        && label_text_follows_field(
                            &c.text.to_string_lossy(),
                            &c.field.to_string_lossy(),
                        ))
                {
                    c.text = SjisString::from_str(&row.field);
                }
                if field_changed {
                    c.field = SjisString::from_str(&row.field);
                    c.sync_t108_for_field(is_construction_field(&row.field));
                }
            }
            if let Body::Caption(c) = &mut r_obj.body {
                if origin.is_none() {
                    c.text = SjisString::from_str("");
                }
                if field_changed {
                    c.field = SjisString::from_str(&row.field);
                    c.sync_t108_for_field(is_construction_field(&row.field));
                }
            }
            let (ly, ry) = if keep_y {
                ([lr[1], lr[3]], [rr[1], rr[3]])
            } else {
                let top = y0 + k as f64 * row_h;
                ([top, top + row_h], [top, top + row_h])
            };
            let (lx, rx) = match label_ratio {
                Some(ratio) => {
                    let div = x0 + (x1 - x0) * ratio.clamp(0.1, 0.6);
                    ([x0, div], [div, x1])
                }
                None => ([lr[0], lr[2]], [rr[0], rr[2]]),
            };
            l_obj.rect = [lx[0], ly[0], lx[1], ly[1]];
            r_obj.rect = [rx[0], ry[0], rx[1], ry[1]];
            placed.push((origin, l_obj, r_obj));
        }

        // 元の部品の位置（重ね順）ごとに、置き換え後の部品を決める
        let mut kept: std::collections::HashMap<usize, Object> = std::collections::HashMap::new();
        let mut added = Vec::new();
        for (origin, l_obj, r_obj) in placed {
            match origin {
                Some(o) => {
                    let (l, r) = region.rows[o];
                    kept.insert(l, l_obj);
                    kept.insert(r, r_obj);
                }
                None => {
                    added.push(l_obj);
                    added.push(r_obj);
                }
            }
        }
        let old: BTreeSet<usize> = region.rows.iter().flat_map(|&(l, r)| [l, r]).collect();
        let anchor = kept
            .keys()
            .copied()
            .max()
            .or_else(|| old.first().copied())
            .unwrap_or(0);

        self.checkpoint(None);
        let objects = std::mem::take(&mut self.template.objects);
        let mut selection = BTreeSet::new();
        for (i, obj) in objects.into_iter().enumerate() {
            if old.contains(&i) {
                if let Some(updated) = kept.remove(&i) {
                    selection.insert(self.template.objects.len());
                    self.template.objects.push(updated);
                }
            } else {
                self.template.objects.push(obj);
            }
            if i == anchor {
                for obj in std::mem::take(&mut added) {
                    selection.insert(self.template.objects.len());
                    self.template.objects.push(obj);
                }
            }
        }
        self.selection = selection;
        true
    }

    fn push_field_row(
        &mut self,
        field: &str,
        origin: (f64, f64),
        label_w: f64,
        value_w: f64,
        h: f64,
    ) -> (usize, usize) {
        let (x, y) = origin;
        let a = self.push_caption(field, field, false, [x, y, x + label_w, y + h]);
        let b = self.push_caption(
            "",
            field,
            true,
            [x + label_w, y, x + label_w + value_w, y + h],
        );
        (a, b)
    }

    /// 「下に行を追加」できるか（編集できる文字項目が選ばれている）
    pub fn can_add_row_below(&self) -> bool {
        self.selected_editable()
            .into_iter()
            .any(|i| matches!(self.template.objects[i].body, Body::Caption(_)))
    }

    /// `i` の文字項目と同じ行にある文字項目（縦の中心が `i` の範囲に入り、左右に隙間なく連なるもの）。順序は重ね順のまま
    fn row_of(&self, i: usize) -> Vec<usize> {
        const GAP: f64 = 0.02;
        let band = self.template.objects[i].normalized();
        let mut row = vec![i];
        loop {
            let next = (0..self.template.objects.len()).find(|&j| {
                if row.contains(&j) || !self.editable(j) {
                    return false;
                }
                let o = &self.template.objects[j];
                if !matches!(o.body, Body::Caption(_)) {
                    return false;
                }
                let r = o.normalized();
                let center = (r[1] + r[3]) / 2.0;
                center >= band[1]
                    && center <= band[3]
                    && row.iter().any(|&m| {
                        let m = self.template.objects[m].normalized();
                        (r[0] - m[2]).max(m[0] - r[2]) <= GAP
                    })
            });
            match next {
                Some(j) => row.push(j),
                None => break,
            }
        }
        row.sort_unstable();
        row
    }

    /// 選んだ文字項目（項目名・項目値の行）の真下に、同じ幅・高さ・書式の行を足す。項目は ROW_ORDER の次に進める。
    /// 足した行と重なる下の部品は、重ならない位置まで押し下げる（空きが足りるなら動かさない。連鎖する）。
    /// 足した行を選び、「元に戻す」は 1 回で戻る。文字項目が選ばれていなければ何もしない（false）。
    /// 足した行か押し下げた部品がカードの下端を超えるときは、何も変えずに理由を `notice` に入れる（false）
    pub fn add_row_below(&mut self) -> bool {
        let sel: Vec<usize> = self
            .selected_editable()
            .into_iter()
            .filter(|&i| matches!(self.template.objects[i].body, Body::Caption(_)))
            .collect();
        if sel.is_empty() {
            return false;
        }
        // 1 つだけ選ばれているときは、その行（左右に隙間なく並ぶ文字項目）ぜんぶを対象にする
        let sel = if let [one] = sel[..] {
            self.row_of(one)
        } else {
            sel
        };
        let (left, top, right, bottom) = sel.iter().fold(
            (f64::MAX, f64::MAX, f64::MIN, f64::MIN),
            |(l, t, r, b), &i| {
                let o = self.template.objects[i].normalized();
                (l.min(o[0]), t.min(o[1]), r.max(o[2]), b.max(o[3]))
            },
        );
        let dy = bottom - top;
        // 足した行と重なる部品だけを、重ならない位置まで押し下げる（空きが足りるなら、だれも動かない）
        let (shifts, placed) =
            self.cascade_push(&sel, bottom, vec![[left, top + dy, right, bottom + dy]]);
        let card_bottom = crate::layout::a4_division(&self.template.header).1;
        let lowest = placed.iter().map(|p| p[3]).fold(f64::MIN, f64::max);
        if lowest > card_bottom + ROW_BELOW_EPS {
            self.notice = Some(format!(
                "カードの下端に収まらないため、行を追加できません（あと {:.1} mm 足りません）。先に下の部品を減らすか、行の高さを小さくしてください",
                (lowest - card_bottom) * tpl::MM_PER_INCH
            ));
            return false;
        }
        self.checkpoint(None);
        for (j, by) in shifts {
            // normalized() の向きに関わらず、上下の端をそのまま by だけずらす
            self.template.objects[j].translate(0.0, by);
        }
        let start = self.template.objects.len();
        for i in sel {
            let mut o = self.template.objects[i].clone();
            o.translate(0.0, dy);
            if let Body::Caption(c) = &mut o.body {
                let old = c.field.to_string_lossy();
                let new = next_row_field(&old).to_string();
                if new != old {
                    // 項目名の見出し（表示する文字が項目名と同じ）も、新しい項目名にそろえる
                    if c.text.to_string_lossy() == old {
                        c.text = SjisString::from_str(&new);
                    }
                    c.field = SjisString::from_str(&new);
                }
            }
            self.template.objects.push(o);
        }
        self.selection = (start..self.template.objects.len()).collect();
        true
    }

    /// `blockers`（動かさない矩形）に重なる部品を、重ならない位置まで下へ押す量を求める。押した部品に重なる、さらに下の部品も
    /// 同じ規則で連鎖して押す（空きが足りるなら、だれも動かない）。対象は、`exclude` 以外の編集できる部品のうち、
    /// 上端が `below` 以上のもの。上から順に見るので、押された部品の新しい位置は、あとの部品の判定にそのまま使える。
    /// 1 つの部品は、押し下げた位置でも、先に動いた部品と重ならなくなるまで、押し下げる量を増やして確かめる。
    /// 戻り値は、押す部品とその量、と、`blockers` と押した部品の新しい位置（カードの下端の検査に使う）
    fn cascade_push(
        &self,
        exclude: &[usize],
        below: f64,
        blockers: Vec<[f64; 4]>,
    ) -> (Vec<(usize, f64)>, Vec<[f64; 4]>) {
        let mut candidates: Vec<usize> = (0..self.template.objects.len())
            .filter(|&j| {
                !exclude.contains(&j)
                    && self.editable(j)
                    && self.template.objects[j].normalized()[1] >= below - ROW_BELOW_EPS
            })
            .collect();
        candidates.sort_by(|&p, &q| {
            let top = |j: usize| self.template.objects[j].normalized()[1];
            top(p).total_cmp(&top(q))
        });
        let mut placed = blockers;
        let mut shifts: Vec<(usize, f64)> = Vec::new();
        for j in candidates {
            let r = self.template.objects[j].normalized();
            let mut by = 0.0_f64;
            loop {
                let next = placed
                    .iter()
                    .filter(|p| {
                        p[2].min(r[2]) - p[0].max(r[0]) > ROW_BELOW_EPS
                            && p[1] < r[3] + by - ROW_BELOW_EPS
                            && p[3] > r[1] + by + ROW_BELOW_EPS
                    })
                    .map(|p| p[3] - r[1])
                    .fold(by, f64::max);
                // 重なる相手の下端が、今の位置より必ず下なので、量は増え続け、いつか止まる
                if next <= by {
                    break;
                }
                by = next;
            }
            if by > 0.0 {
                placed.push([r[0], r[1] + by, r[2], r[3] + by]);
                shifts.push((j, by));
            }
        }
        (shifts, placed)
    }

    /// 文字の大きさを `new_size` pt にするとき、セルの高さを追従させる計画を立てる（まだ何も変えない。#66）。
    /// - `targets` の文字項目と同じ行（一覧の 1 行）の文字項目は、行でいちばん大きい文字に合わせた同じ高さにする。
    ///   高さは、1 行ぶん `大きさ × 1.1 ＋ 3 pt`（初期配置と同じ式）。折り返しで複数行になっているセルは、行数を保つ。
    /// - 上端は動かさず、下端を変える。高くなった分、重なる下の部品は、#56 と同じ規則で連鎖して押し下げる。
    ///   縮めたときは、下の部品を動かさない（隙間ができる）。縦書きの文字項目は、高さを触らない。
    /// - 複数の行を同時に変えるときは、上の行から順に、作業用の写しの上で変える（上の行が押し下げた下の行を、続けて変える）。
    /// - 変えた結果、部品がカードの下端を超えるとき（その部品が、変える前より下へはみ出すとき。すでにはみ出していた
    ///   部品を縮めるのは受け付けるが、別の部品が新たにはみ出すのは断る）は、理由を `Err` で返す。
    pub fn plan_font_size(&self, targets: &[usize], new_size: u16) -> Result<FontSizePlan, String> {
        let mut sim = Document::new(self.template.clone(), "", None);
        for entry in self.layer_entries() {
            let group = entry.members();
            if !group.iter().any(|m| targets.contains(m)) {
                continue;
            }
            let objs = &sim.template.objects;
            // 縦書きの文字項目は、高さが文字の大きさと結び付かないので、触らない
            let members: Vec<usize> = group
                .iter()
                .copied()
                .filter(|&m| matches!(&objs[m].body, Body::Caption(c) if c.fmt[tpl::fmt_off::HORIZONTAL] != 0))
                .collect();
            // 行数は、セルごとではなく行で 1 つ見積もる（行の高さは、行でいちばん大きい文字にそろえてあるので、
            // 小さい文字のセルだけを見ると、そろえた余白を複数行と見誤り、拡大・縮小のたびに高さが累積する）。
            // 行の現在の高さを、変更前のいちばん大きい文字で割って、行数とする
            let (mut old_max, mut new_max, mut row_h_pt) = (1.0_f64, 1.0_f64, 0.0_f64);
            for &m in &members {
                let Body::Caption(c) = &objs[m].body else {
                    continue;
                };
                let old = f64::from(tpl::read_fmt_u16(&c.fmt, tpl::fmt_off::SIZE)).max(1.0);
                let new = if targets.contains(&m) {
                    f64::from(new_size)
                } else {
                    old
                };
                let n = objs[m].normalized();
                old_max = old_max.max(old);
                new_max = new_max.max(new);
                row_h_pt = row_h_pt.max((n[3] - n[1]) * 72.0);
            }
            let lines = ((row_h_pt - CAPTION_PAD_H_PT) / (old_max * LINE_HEIGHT_RATIO))
                .round()
                .max(1.0);
            let need_pt = lines * new_max * LINE_HEIGHT_RATIO + CAPTION_PAD_H_PT;
            let (mut below, mut new_rects) = (f64::MAX, Vec::new());
            for &m in &members {
                let n = objs[m].normalized();
                new_rects.push((m, [n[0], n[1], n[2], n[1] + need_pt / 72.0]));
                below = below.min(n[3]);
            }
            let blockers = new_rects.iter().map(|&(_, r)| r).collect();
            let (shifts, _) = sim.cascade_push(&members, below, blockers);
            for (j, by) in shifts {
                // normalized() の向きに関わらず、上下の端をそのまま by だけずらす
                sim.template.objects[j].translate(0.0, by);
            }
            for (m, r) in new_rects {
                sim.template.objects[m].set_rect(r);
            }
        }
        // 変わった部品（高さを変えた文字項目と、押し下げた部品）
        let card_bottom = crate::layout::a4_division(&self.template.header).1;
        let mut rects = Vec::new();
        // 部品ごとに、カードの下端（すでにはみ出していた部品は、その位置）を超えた量。いちばん大きいものを見る
        let mut excess = 0.0_f64;
        for (i, (before, after)) in self
            .template
            .objects
            .iter()
            .zip(&sim.template.objects)
            .enumerate()
        {
            if before.rect != after.rect {
                rects.push((i, after.rect));
                let limit = card_bottom.max(before.normalized()[3]);
                excess = excess.max(after.normalized()[3] - limit);
            }
        }
        if excess > ROW_BELOW_EPS {
            return Err(format!(
                "カードの下端に収まらないため、文字の大きさを変えられません（あと {:.1} mm 足りません）。先に下の部品を減らすか、行の数や高さを小さくしてください",
                excess * tpl::MM_PER_INCH
            ));
        }
        Ok(FontSizePlan { rects })
    }

    /// `plan_font_size` の計画を、文書に当てる（元に戻す用の記録は、呼び出し側が先に取る）
    pub fn apply_font_size_plan(&mut self, plan: FontSizePlan) {
        for (i, r) in plan.rects {
            self.template.objects[i].set_rect(r);
        }
    }

    fn default_link(&self) -> u32 {
        // 文字項目は写真が 2 枚以上あるときだけ所属写真（1 始まり）を持つ（サンプルの傾向）
        let pictures = self
            .template
            .objects
            .iter()
            .filter(|o| o.is_photo_frame())
            .count();
        if pictures >= 2 {
            self.template
                .objects
                .iter()
                .rev()
                .find(|o| o.kind == KIND_CAPTION)
                .map(|o| o.link)
                .unwrap_or(1)
        } else {
            0
        }
    }

    fn push(&mut self, o: Object) -> usize {
        self.template.objects.push(o);
        let i = self.template.objects.len() - 1;
        self.selection = [i].into();
        i
    }

    pub fn delete_selected(&mut self) -> usize {
        let del: BTreeSet<usize> = self.selected_editable().into_iter().collect();
        if del.is_empty() {
            return 0;
        }
        self.checkpoint(None);
        self.anchor = None;
        let mut i = 0;
        self.template.objects.retain(|_| {
            let keep = !del.contains(&i);
            i += 1;
            keep
        });
        self.selection.clear();
        del.len()
    }

    pub fn copy_selected(&self) -> Vec<Object> {
        self.selected_editable()
            .into_iter()
            .map(|i| self.template.objects[i].clone())
            .collect()
    }

    pub fn paste(&mut self, objs: &[Object], offset: f64) {
        if objs.is_empty() {
            return;
        }
        self.checkpoint(None);
        let start = self.template.objects.len();
        for o in objs {
            let mut o = o.clone();
            o.translate(offset, offset);
            self.template.objects.push(o);
        }
        self.selection = (start..self.template.objects.len()).collect();
    }

    // ----- 位置・大きさ -----

    pub fn move_selected(&mut self, dx: f64, dy: f64, key: Option<&str>) {
        let sel = self.selected_editable();
        if sel.is_empty() {
            return;
        }
        self.checkpoint(key);
        for i in sel {
            self.template.objects[i].translate(dx, dy);
        }
    }

    pub fn bounds(&self, idx: &[usize]) -> Option<[f64; 4]> {
        let mut it = idx.iter().map(|&i| self.template.objects[i].normalized());
        let first = it.next()?;
        Some(it.fold(first, |a, b| {
            [
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[2].max(b[2]),
                a[3].max(b[3]),
            ]
        }))
    }

    pub fn align(&mut self, how: Align) {
        let sel = self.selected_editable();
        if sel.len() < 2 && !matches!(how, Align::CardCenterH | Align::CardCenterV) {
            return;
        }
        let Some(b) = self.bounds(&sel) else { return };
        let frame = crate::layout::card_frame(&self.template);
        self.checkpoint(None);
        for &i in &sel {
            let n = self.template.objects[i].normalized();
            let (w, h) = (n[2] - n[0], n[3] - n[1]);
            let (dx, dy) = match how {
                Align::Left => (b[0] - n[0], 0.0),
                Align::CenterH => ((b[0] + b[2]) / 2.0 - (n[0] + w / 2.0), 0.0),
                Align::Right => (b[2] - n[2], 0.0),
                Align::Top => (0.0, b[1] - n[1]),
                Align::CenterV => (0.0, (b[1] + b[3]) / 2.0 - (n[1] + h / 2.0)),
                Align::Bottom => (0.0, b[3] - n[3]),
                Align::CardCenterH => (frame.width / 2.0 - (n[0] + w / 2.0), 0.0),
                Align::CardCenterV => (0.0, frame.height / 2.0 - (n[1] + h / 2.0)),
            };
            self.template.objects[i].translate(dx, dy);
        }
    }

    /// 間隔を等しくする（横 / 縦）
    /// 選んだ文字項目を行ごとにまとめ、いちばん上の行（列が 2 つ以上）の列の区切りに、ほかの行の列をそろえる。
    /// 列の数が違う行はそのまま。動かす物が無ければ何もしない（false）。「元に戻す」は 1 回で戻る
    pub fn align_table_columns(&mut self) -> bool {
        let mut sel: Vec<(usize, [f64; 4])> = self
            .selected_editable()
            .into_iter()
            .filter(|&i| matches!(self.template.objects[i].body, Body::Caption(_)))
            .map(|i| (i, self.template.objects[i].normalized()))
            .collect();
        sel.sort_by(|a, b| (a.1[1] + a.1[3]).total_cmp(&(b.1[1] + b.1[3])));
        // 縦の中心が、行の先頭の部品の高さに入る物を、同じ行とする
        let mut rows: Vec<Vec<(usize, [f64; 4])>> = Vec::new();
        for item in sel {
            let center = (item.1[1] + item.1[3]) / 2.0;
            match rows.last_mut() {
                Some(row) if center >= row[0].1[1] && center <= row[0].1[3] => row.push(item),
                _ => rows.push(vec![item]),
            }
        }
        for row in &mut rows {
            row.sort_by(|a, b| a.1[0].total_cmp(&b.1[0]));
        }
        let Some(reference) = rows.iter().position(|r| r.len() >= 2) else {
            return false;
        };
        let mut moves: Vec<(usize, f64, f64)> = Vec::new();
        for (r, row) in rows.iter().enumerate() {
            if r == reference || row.len() != rows[reference].len() {
                continue;
            }
            for (item, base) in row.iter().zip(&rows[reference]) {
                if (item.1[0] - base.1[0]).abs() > 1e-9 || (item.1[2] - base.1[2]).abs() > 1e-9 {
                    moves.push((item.0, base.1[0], base.1[2]));
                }
            }
        }
        if moves.is_empty() {
            return false;
        }
        self.checkpoint(None);
        for (i, x0, x1) in moves {
            let r = &mut self.template.objects[i].rect;
            r[0] = x0;
            r[2] = x1;
        }
        true
    }

    pub fn distribute(&mut self, horizontal: bool) {
        let mut sel = self.selected_editable();
        if sel.len() < 3 {
            return;
        }
        let a = if horizontal { 0 } else { 1 };
        sel.sort_by(|&x, &y| {
            let nx = self.template.objects[x].normalized();
            let ny = self.template.objects[y].normalized();
            nx[a]
                .partial_cmp(&ny[a])
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let ns: Vec<[f64; 4]> = sel
            .iter()
            .map(|&i| self.template.objects[i].normalized())
            .collect();
        let total: f64 = ns.iter().map(|n| n[a + 2] - n[a]).sum();
        let span = ns.last().unwrap()[a + 2] - ns[0][a];
        let gap = (span - total) / (ns.len() - 1) as f64;
        self.checkpoint(None);
        let mut pos = ns[0][a];
        for (k, &i) in sel.iter().enumerate() {
            let d = pos - ns[k][a];
            let (dx, dy) = if horizontal { (d, 0.0) } else { (0.0, d) };
            self.template.objects[i].translate(dx, dy);
            pos += ns[k][a + 2] - ns[k][a] + gap;
        }
    }

    /// 幅・高さを最初に選んだ物に揃える
    pub fn match_size(&mut self, width: bool, height: bool) {
        let sel = self.selected_editable();
        if sel.len() < 2 {
            return;
        }
        let n0 = self.template.objects[sel[0]].normalized();
        self.checkpoint(None);
        for &i in &sel[1..] {
            let n = self.template.objects[i].normalized();
            self.template.objects[i].set_rect([
                n[0],
                n[1],
                if width { n[0] + (n0[2] - n0[0]) } else { n[2] },
                if height { n[1] + (n0[3] - n0[1]) } else { n[3] },
            ]);
        }
    }

    /// 重なり順の変更（最前面 = 末尾に移す）
    pub fn reorder(&mut self, to_front: bool) {
        let sel = self.selected_editable();
        if sel.is_empty() {
            return;
        }
        self.checkpoint(None);
        self.anchor = None;
        let set: BTreeSet<usize> = sel.into_iter().collect();
        let (picked, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.template.objects)
            .into_iter()
            .enumerate()
            .partition(|(i, _)| set.contains(i));
        let picked: Vec<Object> = picked.into_iter().map(|(_, o)| o).collect();
        let rest: Vec<Object> = rest.into_iter().map(|(_, o)| o).collect();
        let n = picked.len();
        if to_front {
            let start = rest.len();
            self.template.objects = rest.into_iter().chain(picked).collect();
            self.selection = (start..start + n).collect();
        } else {
            self.template.objects = picked.into_iter().chain(rest).collect();
            self.selection = (0..n).collect();
        }
    }

    /// カードの分割数・向きを変える（物の位置はそのまま）
    pub fn set_layout(&mut self, cols: u16, rows: u16, portrait: bool) {
        let h = &self.template.header;
        if h.cols == cols && h.rows == rows && h.is_portrait() == portrait {
            return;
        }
        self.checkpoint(None);
        let h = &mut self.template.header;
        h.cols = cols;
        h.rows = rows;
        h.orientation = portrait as u32;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    CenterH,
    Right,
    Top,
    CenterV,
    Bottom,
    CardCenterH,
    CardCenterV,
}

// ---------------------------------------------------------------------------
// テンプレートの置き場（本体のエクスポート形式: TMPEXP\expinf, TMPEXP\TEMP1x3_V\名前.TPL）

#[derive(Clone, Debug)]
pub struct LibraryEntry {
    pub folder: String,
    pub name: String,
    pub path: PathBuf,
}

#[derive(Clone, Debug, Default)]
pub struct Library {
    pub root: PathBuf,
    pub entries: Vec<LibraryEntry>,
    /// expinf があり中身が本体の書き出しと同じか
    pub is_export: bool,
}

impl Library {
    pub fn scan(root: &Path) -> Result<Self, String> {
        let mut entries = Vec::new();
        let rd =
            std::fs::read_dir(root).map_err(|e| format!("{} を開けません: {e}", root.display()))?;
        for sub in rd.flatten() {
            let p = sub.path();
            let Some(folder) = p.file_name().map(|s| s.to_string_lossy().into_owned()) else {
                continue;
            };
            if !p.is_dir() || tpl::parse_folder_name(&folder).is_none() {
                continue;
            }
            let Ok(files) = std::fs::read_dir(&p) else {
                continue;
            };
            for f in files.flatten() {
                let fp = f.path();
                if fp
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("tpl"))
                {
                    let name = fp
                        .file_stem()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    entries.push(LibraryEntry {
                        folder: folder.clone(),
                        name,
                        path: fp,
                    });
                }
            }
        }
        entries.sort_by(|a, b| a.folder.cmp(&b.folder).then_with(|| a.name.cmp(&b.name)));
        let is_export =
            std::fs::read(root.join("expinf")).is_ok_and(|d| d.starts_with(b"Ver7.10Template"));
        Ok(Self {
            root: root.to_path_buf(),
            entries,
            is_export,
        })
    }

    /// この置き場の中で、テンプレートを保存する場所
    pub fn path_for(&self, header: &Header, name: &str) -> PathBuf {
        self.root
            .join(header.folder_name())
            .join(format!("{name}.TPL"))
    }
}

/// 本体の「テンプレートのインポート」で取り込める形で書き出す。
/// `dest` の下に TMPEXP フォルダを作り（既にあれば足す）、expinf とレイアウト別フォルダを置く。
/// 既にある同名ファイルは `overwrite` が真のときだけ置き換える。書いたファイルを返す。
pub fn export_templates(
    dest: &Path,
    items: &[(String, Template)],
    overwrite: bool,
) -> Result<Vec<PathBuf>, String> {
    let root = if dest
        .file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case("TMPEXP"))
    {
        dest.to_path_buf()
    } else {
        dest.join("TMPEXP")
    };
    std::fs::create_dir_all(&root).map_err(|e| format!("{} を作れません: {e}", root.display()))?;
    let inf = root.join("expinf");
    if !inf.exists() {
        std::fs::write(&inf, EXPINF_TEXT)
            .map_err(|e| format!("{} を書けません: {e}", inf.display()))?;
    }
    let mut written = Vec::new();
    for (name, t) in items {
        validate_name(name)?;
        let dir = root.join(t.header.folder_name());
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("{} を作れません: {e}", dir.display()))?;
        let path = dir.join(format!("{}.TPL", name.trim()));
        if path.exists() && !overwrite {
            return Err(format!(
                "{} と同名のテンプレートが既にあります。",
                name.trim()
            ));
        }
        let bytes = t.to_bytes();
        Template::parse(&bytes)
            .map_err(|e| format!("{name} の書き出し内容を確認できません（{e}）"))?;
        std::fs::write(&path, bytes)
            .map_err(|e| format!("{} を書けません: {e}", path.display()))?;
        written.push(path);
    }
    Ok(written)
}

/// 最初の形に並べる行の項目（上から）
const STARTER_FIELDS: [&str; 5] = ["工種", "種別", "写真タイトル", "撮影箇所", "撮影年月日"];
/// 幅が高さのこの倍数以上のカードは、写真を左・表を右に置く（実物の 1×3・1×4 縦がこの並び）。
/// それ以外（1×1 縦横・1×2 縦・2×1 横・2×2 横・4×5 縦・5×5 縦など）は、写真を上・表を下に置く
const WIDE_CARD_ASPECT: f64 = 2.0;
/// 最初の形の余白・写真と表のすきま（インチ）
const STARTER_MARGIN: f64 = 0.1;
/// 見本の文字の大きさ（pt）。小さいカードでは幅に合わせて縮め、下限は `STARTER_MIN_SIZE_PT`
const STARTER_SIZE_PT: f64 = 12.0;
const STARTER_MIN_SIZE_PT: f64 = 1.0;
/// 表の高さが、写真に使える高さ（余白とすきまを除いた高さ）のどこまでを占めてよいか
const STARTER_TABLE_MAX_RATIO: f64 = 0.5;
/// 1 行ぶんの文字の高さ / 文字の大きさ（描画側の行間 1.05 に、フォントの余裕を足した値）
const LINE_HEIGHT_RATIO: f64 = 1.1;
/// 項目名の列が、描ける幅（左右の余白を除く）の何割までを使ってよいか
const STARTER_LABEL_MAX_RATIO: f64 = 0.55;
/// 文字項目が、左右の内側に取る余白の合計（pt）。実機（本体）で測ると、1×3 縦では 12pt の「写真タイトル」
/// （72pt）が 76.9pt の列に収まり、4×5 縦では 10pt（60pt）が 63pt の列で折り返された。本体の余白は
/// 3pt より大きく 4.9pt 以下なので、余裕を見て 7pt とする（このアプリの描画の 2.83pt より大きい）
const CAPTION_PAD_W_PT: f64 = 7.0;
/// 文字項目が、上下の内側に取る余白の合計（pt）
const CAPTION_PAD_H_PT: f64 = 3.0;

/// 項目名の列の幅と行の高さに、`longest` 文字の項目名が 1 行で収まる文字の大きさ（pt, 整数）。
/// 折り返す・行より高いと、後半が欠ける
fn fitting_size(label_w: f64, row_h: f64, longest: f64) -> f64 {
    let by_width = (label_w * 72.0 - CAPTION_PAD_W_PT) / longest;
    let by_height = (row_h * 72.0 - CAPTION_PAD_H_PT) / LINE_HEIGHT_RATIO;
    by_width
        .min(by_height)
        .floor()
        .clamp(STARTER_MIN_SIZE_PT, STARTER_SIZE_PT)
}

/// 写真枠 1 つと、項目名・項目値の行を並べた最初の形。カードの縦横比で、実物に多い並べ方を選ぶ
/// （横長は写真が左・表が右、それ以外は写真が上・表が下）。文字は、小さいカードでも項目名が
/// 1 行に収まり、物がすべてカードの中に収まる大きさに縮める
pub fn starter_template(header: Header) -> Template {
    let mut doc = Document::new(
        Template {
            header,
            ..Default::default()
        },
        "",
        None,
    );
    let frame = crate::layout::card_frame(&doc.template);
    let (w, h) = (frame.width, frame.height);
    let m = STARTER_MARGIN;
    let rows = STARTER_FIELDS.len() as f64;
    let longest = STARTER_FIELDS
        .iter()
        .map(|f| f.chars().count())
        .max()
        .unwrap_or(1) as f64;
    // 写真の枠、表の左上、項目名・項目値の列の幅、行の高さ、文字の大きさ
    let (photo, origin, label_w, value_w, row_h, size);
    if w >= h * WIDE_CARD_ASPECT {
        let photo_w = (w * 0.56).min(h * 1.33);
        photo = [m, m, m + photo_w, h - m];
        let x = m + photo_w + m;
        let room = w - x - m;
        origin = (x, m);
        // 標準の大きさ（12pt）の項目名が収まる幅までは広げる（収まらない狭いカードは、文字を縮める）
        let label_for_std = (longest * STARTER_SIZE_PT + CAPTION_PAD_W_PT) / 72.0;
        label_w = (room * 0.32).max(0.5).max(label_for_std).min(room * 0.6);
        value_w = room - label_w;
        row_h = 0.25_f64.min((h - 2.0 * m) / rows);
        size = fitting_size(label_w, row_h, longest);
    } else {
        // 文字の大きさは、幅（項目名が 1 行に収まる）と高さ（表が写真に使える高さの半分までに収まる）の
        // 両方で制限する。どちらも満たせない極端に小さいカードでも、写真の高さが正になる
        let avail = w - 2.0 * m;
        let table_room = (h - 2.0 * m - STARTER_MARGIN) * STARTER_TABLE_MAX_RATIO;
        let by_width = (avail * 72.0 * STARTER_LABEL_MAX_RATIO - CAPTION_PAD_W_PT) / longest;
        let by_height = (table_room * 72.0 / rows - CAPTION_PAD_H_PT) / LINE_HEIGHT_RATIO;
        size = by_width
            .min(by_height)
            .floor()
            .clamp(STARTER_MIN_SIZE_PT, STARTER_SIZE_PT);
        label_w = ((longest * size + CAPTION_PAD_W_PT) / 72.0)
            .max(avail * 0.32)
            .min(avail * 0.8);
        value_w = avail - label_w;
        // 行の高さは、文字の高さが入る分を下限にして、残りで写真の高さを半分ほど残すよう縮める
        let row_min = (size * LINE_HEIGHT_RATIO + CAPTION_PAD_H_PT) / 72.0;
        row_h = row_min.max(0.25_f64.min(table_room * 0.9 / rows));
        let table_top = h - m - row_h * rows;
        photo = [m, m, w - m, table_top - STARTER_MARGIN];
        origin = (m, table_top);
    }
    doc.add_picture(photo);
    for (k, f) in STARTER_FIELDS.iter().enumerate() {
        let at = (origin.0, origin.1 + k as f64 * row_h);
        let (a, b) = doc.add_field_row(f, at, label_w, value_w, row_h);
        for i in [a, b] {
            if let Body::Caption(c) = &mut doc.template.objects[i].body {
                tpl::Fmt(&mut c.fmt).set_u16(tpl::fmt_off::SIZE, size as u16);
            }
        }
    }
    doc.template
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    fn doc_with(n: usize) -> Document {
        let mut d = Document::new(Template::default(), "t", None);
        for k in 0..n {
            let x = k as f64;
            d.add_caption("a", "", false, [x, 0.0, x + 0.5, 0.2 + k as f64 * 0.1]);
        }
        d
    }

    /// 履歴も未保存の印も選択も無い状態から始める
    fn clean_doc(n: usize) -> Document {
        let mut d = doc_with(n);
        d.undo.clear();
        d.redo.clear();
        d.coalesce = None;
        d.dirty = false;
        d.selection.clear();
        d
    }

    #[test]
    fn names_are_validated() {
        let cases = [
            ("工事写真", true),
            ("", false),
            ("a/b", false),
            ("x?y", false),
            ("  ", false),
        ];
        for (name, ok) in cases {
            assert_eq!(validate_name(name).is_ok(), ok, "{name:?}");
        }
    }

    #[test]
    fn undo_redo_restores_state() {
        let mut d = doc_with(2);
        let before = d.template.clone();
        d.select_all();
        d.move_selected(1.0, 1.0, None);
        assert_ne!(d.template, before);
        d.undo();
        assert_eq!(d.template, before);
        d.redo();
        assert_ne!(d.template, before);
    }

    #[test]
    fn coalesced_moves_make_one_undo_step() {
        let mut d = doc_with(1);
        let before = d.template.clone();
        d.select_all();
        for _ in 0..5 {
            d.move_selected(0.1, 0.0, Some("nudge"));
        }
        d.undo();
        assert_eq!(d.template, before);
    }

    #[test]
    fn align_and_distribute() {
        let cases = [
            (Align::Left, 0usize, 0.0),
            (Align::Right, 2, 2.5),
            (Align::Top, 1, 0.0),
        ];
        for (how, edge, expected) in cases {
            let mut d = doc_with(3);
            d.select_all();
            d.align(how);
            for o in &d.template.objects {
                assert!((o.normalized()[edge] - expected).abs() < 1e-9, "{how:?}");
            }
        }
        let mut d = doc_with(3);
        d.template.objects[1].rect = [0.6, 0.0, 1.1, 0.2];
        d.select_all();
        d.distribute(true);
        let n: Vec<_> = d.template.objects.iter().map(Object::normalized).collect();
        let g1 = n[1][0] - n[0][2];
        let g2 = n[2][0] - n[1][2];
        assert!((g1 - g2).abs() < 1e-9);
    }

    #[test]
    fn reorder_moves_selection() {
        let mut d = doc_with(3);
        d.selection = [0].into();
        let first = d.template.objects[0].clone();
        d.reorder(true);
        assert_eq!(d.template.objects[2], first);
        assert_eq!(d.selection, [2].into());
    }

    #[test]
    fn passthrough_objects_are_not_edited() {
        let mut d = doc_with(1);
        d.template.objects.push(Object {
            tag_version: 3,
            kind: tpl::KIND_RECT,
            link: 0,
            rect: [0.0, 0.0, 1.0, 1.0],
            body: Body::Passthrough(vec![0; 81]),
            trailer: Some(0),
        });
        let raw_before = d.template.objects[1].clone();
        d.select_all();
        d.move_selected(1.0, 1.0, None);
        assert_eq!(d.template.objects[1], raw_before);
        assert_eq!(d.delete_selected(), 1);
        assert_eq!(d.template.objects, vec![raw_before]);
    }

    #[test]
    fn export_creates_import_layout() {
        let dir = std::env::temp_dir().join(format!("cts-export-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let t = starter_template(Header::default());
        let written = export_templates(&dir, &[("見本".into(), t.clone())], false).expect("export");
        assert_eq!(written.len(), 1);
        assert!(written[0].ends_with("TMPEXP/TEMP1x3_V/見本.TPL"));
        assert_eq!(
            std::fs::read(dir.join("TMPEXP/expinf")).unwrap(),
            EXPINF_TEXT
        );
        assert_eq!(
            Template::parse(&std::fs::read(&written[0]).unwrap()).unwrap(),
            t
        );
        assert!(export_templates(&dir, &[("見本".into(), t.clone())], false).is_err());
        assert!(export_templates(&dir, &[("見本".into(), t)], true).is_ok());
        let lib = Library::scan(&dir.join("TMPEXP")).unwrap();
        assert!(lib.is_export);
        assert_eq!(lib.entries.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ----- 名前 -----

    #[test]
    fn name_validation_messages() {
        let long = "あ".repeat(101);
        let ok_long = "あ".repeat(100);
        let cases: Vec<(&str, Option<&str>)> = vec![
            ("工事写真", None),
            ("  前後に空白  ", None),
            (ok_long.as_str(), None),
            ("", Some("入力してください")),
            ("\t", Some("入力してください")),
            ("a\\b", Some("使用できない文字")),
            ("a|b", Some("使用できない文字")),
            ("a\nb", Some("使用できない文字")),
            ("😀", Some("扱えない文字")),
            (long.as_str(), Some("長すぎ")),
        ];
        for (name, err) in cases {
            match (validate_name(name), err) {
                (Ok(()), None) => {}
                (Err(e), Some(part)) => assert!(e.contains(part), "{name:?}: {e}"),
                (got, want) => panic!("{name:?}: {got:?} / {want:?}"),
            }
        }
    }

    // ----- 元に戻す -----

    #[test]
    fn new_change_clears_redo_and_caps_history() {
        let mut d = doc_with(1);
        d.select_all();
        d.move_selected(1.0, 0.0, None);
        d.undo();
        assert!(d.can_redo());
        d.move_selected(2.0, 0.0, None);
        assert!(!d.can_redo(), "新しい操作でやり直しは消える");
        for _ in 0..250 {
            d.move_selected(0.01, 0.0, None);
        }
        let mut n = 0;
        while d.can_undo() {
            d.undo();
            n += 1;
        }
        assert_eq!(n, 200, "履歴は 200 段まで");
    }

    #[test]
    fn undo_and_redo_on_empty_history_do_nothing() {
        let mut d = clean_doc(1);
        let before = d.template.clone();
        d.undo();
        d.redo();
        assert_eq!(d.template, before);
        assert!(!d.dirty);
        assert!(!d.can_undo() && !d.can_redo());
    }

    #[test]
    fn undo_restores_selection_too() {
        let mut d = doc_with(3);
        d.selection = [0, 2].into();
        d.move_selected(1.0, 0.0, None);
        d.selection = [1].into();
        d.undo();
        assert_eq!(d.selection, [0, 2].into());
        d.redo();
        assert_eq!(d.selection, [1].into());
    }

    #[test]
    fn coalesce_key_changes_start_new_steps() {
        let mut d = clean_doc(1);
        d.select_all();
        d.move_selected(0.1, 0.0, Some("a"));
        d.move_selected(0.1, 0.0, Some("a"));
        d.move_selected(0.1, 0.0, Some("b"));
        d.end_coalesce();
        d.move_selected(0.1, 0.0, Some("b"));
        let mut n = 0;
        while d.can_undo() {
            d.undo();
            n += 1;
        }
        assert_eq!(n, 3);
    }

    // ----- 追加・削除・複製 -----

    #[test]
    fn add_picture_inherits_from_existing_picture_but_clears_paths() {
        let mut d = Document::new(Template::default(), "t", None);
        let mut p = PictureBody {
            frame_style: 0x99,
            guid: SjisString::from_str("guid"),
            path: SjisString::from_str("C:\\a.jpg"),
            ..PictureBody::default()
        };
        p.e8 = 7;
        d.template
            .objects
            .push(Object::new(Body::Picture(p), [0.0, 0.0, 1.0, 1.0]));
        let i = d.add_picture([2.0, 0.0, 3.0, 1.0]);
        assert_eq!(d.selection, [i].into());
        match &d.template.objects[i].body {
            Body::Picture(p) => {
                assert_eq!((p.frame_style, p.e8), (0x99, 7), "未解明の値は引き継ぐ");
                assert!(p.guid.is_empty() && p.path.is_empty());
            }
            _ => unreachable!(),
        }
        assert!(d.dirty);
    }

    #[test]
    fn add_caption_inherits_format_of_same_role() {
        let mut d = Document::new(Template::default(), "t", None);
        let mut label = CaptionBody::new("固定", "", false, 20);
        label.border = 0;
        d.template
            .objects
            .push(Object::new(Body::Caption(label), [0.0, 0.0, 1.0, 1.0]));
        let a = d.add_caption("新しい項目名", "工種", false, [0.0, 1.0, 1.0, 2.0]);
        let b = d.add_caption("", "工種", true, [1.0, 1.0, 2.0, 2.0]);
        let get = |i: usize| match &d.template.objects[i].body {
            Body::Caption(c) => c.clone(),
            _ => unreachable!(),
        };
        let (ca, cb) = (get(a), get(b));
        assert_eq!(ca.border, 0, "同じ役割の物から書式を引き継ぐ");
        assert_eq!(ca.text.to_string_lossy(), "新しい項目名");
        assert_eq!(ca.value.to_string_lossy(), "0");
        assert_eq!(cb.border, 1, "項目値は既定の書式");
        assert_eq!(cb.is_value, 1);
        assert_eq!(tpl::read_fmt_u16(&cb.fmt, tpl::fmt_off::SIZE), 12);
    }

    #[test]
    fn add_caption_does_not_inherit_from_fixed_text() {
        // is_value = -1（固定文字）は項目名とも項目値とも別。新しい部品の書式の見本にしない
        let mut d = Document::new(Template::default(), "t", None);
        let mut fixed = CaptionBody::new("撮影日", "", false, 20);
        fixed.is_value = -1;
        fixed.t108 = -1;
        fixed.border = 0;
        d.template
            .objects
            .push(Object::new(Body::Caption(fixed), [0.0, 0.0, 1.0, 1.0]));
        let a = d.add_caption("項目名", "工種", false, [0.0, 1.0, 1.0, 2.0]);
        let b = d.add_caption("", "工種", true, [1.0, 1.0, 2.0, 2.0]);
        for (i, expect) in [(a, 0), (b, 1)] {
            let Body::Caption(c) = &d.template.objects[i].body else {
                unreachable!()
            };
            assert_eq!((c.is_value, c.t108, c.border), (expect, 0, 1));
        }
    }

    #[test]
    fn caption_link_follows_picture_count() {
        let mut d = Document::new(Template::default(), "t", None);
        d.add_picture([0.0, 0.0, 1.0, 1.0]);
        let a = d.add_caption("a", "", false, [0.0; 4]);
        assert_eq!(d.template.objects[a].link, 0, "写真 1 枚なら所属なし");
        d.add_picture([2.0, 0.0, 3.0, 1.0]);
        // 写真が 2 枚以上あるとき: 直前の文字項目の所属を引き継ぐ（それが 0 なら 0 のまま）
        let b = d.add_caption("b", "", false, [0.0; 4]);
        assert_eq!(d.template.objects[b].link, 0);
        d.template.objects[b].link = 2;
        let c = d.add_caption("c", "", false, [0.0; 4]);
        assert_eq!(d.template.objects[c].link, 2);
        // 文字項目がまだ無ければ 1 枚目の写真
        let mut d = Document::new(Template::default(), "t", None);
        d.add_picture([0.0, 0.0, 1.0, 1.0]);
        d.add_picture([2.0, 0.0, 3.0, 1.0]);
        let first = d.add_caption("a", "", false, [0.0; 4]);
        assert_eq!(d.template.objects[first].link, 1);
    }

    #[test]
    fn field_row_adds_label_then_value() {
        let mut d = Document::new(Template::default(), "t", None);
        let (a, b) = d.add_field_row("工種", (1.0, 1.0), 0.5, 1.5, 0.25);
        assert_eq!((a, b), (0, 1));
        assert_eq!(d.template.objects[0].rect, [1.0, 1.0, 1.5, 1.25]);
        assert_eq!(d.template.objects[1].rect, [1.5, 1.0, 3.0, 1.25]);
        assert_eq!(d.selection, [1].into());
        // 名前と値は「元に戻す」1 回で行ごと戻る
        d.undo();
        assert!(d.template.objects.is_empty());
        assert!(!d.can_undo());
        d.redo();
        assert_eq!(d.template.objects.len(), 2);
    }

    #[test]
    fn next_row_field_follows_the_standard_order() {
        let cases = [
            ("工種", "種別"),
            ("種別", "細別"),
            ("細別", "写真タイトル"),
            ("写真タイトル", "撮影箇所"),
            ("撮影箇所", "撮影年月日"),
            ("撮影年月日", "請負者説明文"),
            // 最後の項目・並びに無い項目・空は、そのまま
            ("請負者説明文", "請負者説明文"),
            ("施工管理値", "施工管理値"),
            ("", ""),
        ];
        for (from, to) in cases {
            assert_eq!(next_row_field(from), to, "{from}");
        }
    }

    #[test]
    fn add_row_below_copies_the_row_and_advances_the_field() {
        let mut d = Document::new(Template::default(), "t", None);
        let (a, b) = d.add_field_row("工種", (1.0, 1.0), 0.5, 1.5, 0.25);
        d.selection = [a, b].into();
        d.undo.clear();
        assert!(d.add_row_below());
        assert_eq!(d.template.objects.len(), 4);
        // 真下（高さ 0.25 in）に、同じ幅・高さで並ぶ
        assert_eq!(d.template.objects[2].rect, [1.0, 1.25, 1.5, 1.5]);
        assert_eq!(d.template.objects[3].rect, [1.5, 1.25, 3.0, 1.5]);
        let (Body::Caption(label), Body::Caption(value)) =
            (&d.template.objects[2].body, &d.template.objects[3].body)
        else {
            panic!("文字項目のはず")
        };
        // 項目名の見出しと項目値の項目が、次の項目に進む
        assert_eq!(label.field.to_string_lossy(), "種別");
        assert_eq!(label.text.to_string_lossy(), "種別");
        assert!(!label.is_value_cell());
        assert_eq!(value.field.to_string_lossy(), "種別");
        assert!(value.is_value_cell());
        // 足した行が選ばれ、元の行はそのまま
        assert_eq!(d.selection, [2, 3].into());
        let Body::Caption(orig) = &d.template.objects[0].body else {
            panic!()
        };
        assert_eq!(orig.field.to_string_lossy(), "工種");
        // 「元に戻す」は 1 回で行ごと戻る
        d.undo();
        assert_eq!(d.template.objects.len(), 2);
        assert!(!d.can_undo());
    }

    #[test]
    fn add_row_below_repeats_to_build_a_table() {
        let mut d = Document::new(Template::default(), "t", None);
        let (a, b) = d.add_field_row("工種", (0.0, 0.0), 0.5, 1.5, 0.25);
        d.selection = [a, b].into();
        for _ in 0..3 {
            assert!(d.add_row_below());
        }
        let fields: Vec<String> = d
            .template
            .objects
            .iter()
            .filter_map(|o| match &o.body {
                Body::Caption(c) if c.is_value_cell() => Some(c.field.to_string_lossy()),
                _ => None,
            })
            .collect();
        assert_eq!(fields, ["工種", "種別", "細別", "写真タイトル"]);
        // 行は隙間なく下へ積まれる
        let ys: Vec<f64> = d.template.objects.iter().map(|o| o.rect[1]).collect();
        assert_eq!(ys, [0.0, 0.0, 0.25, 0.25, 0.5, 0.5, 0.75, 0.75]);
    }

    #[test]
    fn add_row_below_with_several_rows_copies_the_block() {
        let mut d = Document::new(Template::default(), "t", None);
        d.add_field_row("工種", (0.0, 0.0), 0.5, 1.5, 0.25);
        d.add_field_row("種別", (0.0, 0.25), 0.5, 1.5, 0.25);
        d.select_all();
        assert!(d.add_row_below());
        assert_eq!(d.template.objects.len(), 8);
        // 2 行ぶん（高さ 0.5 in）下へ。それぞれ次の項目に進む
        assert_eq!(d.template.objects[4].rect[1], 0.5);
        let fields: Vec<String> = d.template.objects[4..]
            .iter()
            .map(|o| match &o.body {
                Body::Caption(c) => c.field.to_string_lossy(),
                _ => unreachable!(),
            })
            .collect();
        assert_eq!(fields, ["種別", "種別", "細別", "細別"]);
    }

    #[test]
    fn add_row_below_keeps_fixed_text_and_ignores_non_captions() {
        let mut d = Document::new(Template::default(), "t", None);
        let fixed = d.add_caption("撮影日", "", false, [0.0, 0.0, 0.5, 0.25]);
        d.selection = [fixed].into();
        assert!(d.add_row_below());
        let Body::Caption(c) = &d.template.objects[1].body else {
            panic!()
        };
        // 項目に結び付かない固定の文字は、そのまま
        assert_eq!(c.text.to_string_lossy(), "撮影日");
        assert_eq!(c.field.to_string_lossy(), "");

        // 文字項目が選ばれていなければ何もせず、「元に戻す」の履歴も積まない
        let mut d = Document::new(Template::default(), "t", None);
        let pic = d.add_picture([0.0, 0.0, 1.0, 1.0]);
        d.selection = [pic].into();
        d.undo.clear();
        assert!(!d.add_row_below());
        assert_eq!(d.template.objects.len(), 1);
        assert!(!d.can_undo());
        d.selection.clear();
        assert!(!d.add_row_below());
    }

    /// 部品 1 つが 1 行の一覧（並びは `order`）での、クリックによる選択
    fn click_order(d: &mut Document, i: usize, mods: ClickMods, order: &[usize]) {
        let groups: Vec<Vec<usize>> = order.iter().map(|&x| vec![x]).collect();
        d.click_select_groups(&[i], mods, &groups);
    }

    /// 部品が 5 つ（番号 0〜4）の文書
    fn doc_with_five() -> Document {
        let mut d = Document::new(Template::default(), "t", None);
        for k in 0..5 {
            let y = k as f64 * 0.3;
            d.add_caption("字", "", false, [0.0, y, 1.0, y + 0.25]);
        }
        d.selection.clear();
        d
    }

    /// 項目名・項目値の行が 3 つ（高さ 0.25 in、12 pt。部品 0〜5）、その直下に注記（6）、離れた所にもう 1 つ（7）
    fn three_rows_with_notes() -> Document {
        let mut d = Document::new(Template::default(), "t", None);
        d.add_field_row("工種", (0.0, 0.0), 1.0, 2.0, 0.25);
        d.add_field_row("種別", (0.0, 0.25), 1.0, 2.0, 0.25);
        d.add_field_row("細別", (0.0, 0.5), 1.0, 2.0, 0.25);
        d.add_caption("注記", "", false, [0.0, 0.75, 3.0, 1.0]);
        d.add_caption("離れた注記", "", false, [0.0, 2.0, 3.0, 2.25]);
        d
    }

    fn set_size(d: &mut Document, i: usize, pt: u16) {
        let Body::Caption(c) = &mut d.template.objects[i].body else {
            panic!("文字項目のはず")
        };
        let at = tpl::fmt_off::SIZE;
        c.fmt[at..at + 2].copy_from_slice(&pt.to_le_bytes());
    }

    /// 1 行ぶんの高さ（in）。初期配置と同じ式
    fn one_line_height(pt: f64) -> f64 {
        (pt * 1.1 + 3.0) / 72.0
    }

    #[test]
    fn font_size_plan_makes_the_cell_height_follow() {
        let (h24, h12, h8) = (
            one_line_height(24.0),
            one_line_height(12.0),
            one_line_height(8.0),
        );
        type Rects = Vec<(usize, [f64; 4])>;
        // (名前, 先に変える大きさ, 変える部品, 新しい大きさ, 変わる部品の新しい矩形。載っていない部品は動かない)
        type Case = (&'static str, Vec<(usize, u16)>, Vec<usize>, u16, Rects);
        let grown_first_row: Rects = vec![
            (0, [0.0, 0.0, 1.0, h24]),
            (1, [1.0, 0.0, 3.0, h24]),
            (2, [0.0, h24, 1.0, h24 + 0.25]),
            (3, [1.0, h24, 3.0, h24 + 0.25]),
            (4, [0.0, h24 + 0.25, 1.0, h24 + 0.5]),
            (5, [1.0, h24 + 0.25, 3.0, h24 + 0.5]),
            (6, [0.0, h24 + 0.5, 3.0, h24 + 0.75]),
        ];
        let cases: Vec<Case> = vec![
            (
                "大きくすると、その行（項目名と値）が同じ高さに伸び、下の部品が連鎖して押し下げられる",
                vec![],
                vec![0],
                24,
                grown_first_row.clone(),
            ),
            (
                "縮めると、行の高さが縮み、下の部品は動かない",
                vec![],
                vec![0, 1],
                8,
                vec![(0, [0.0, 0.0, 1.0, h8]), (1, [1.0, 0.0, 3.0, h8])],
            ),
            (
                "項目名だけ縮めても、値が 12pt のままなら、行の高さは 12pt に合う",
                vec![],
                vec![0],
                8,
                vec![(0, [0.0, 0.0, 1.0, h12]), (1, [1.0, 0.0, 3.0, h12])],
            ),
            (
                "同じ行に、もっと大きい文字があるときは、その文字に合わせる（項目名を小さくしても、値の 24pt に合う）",
                vec![(1, 24)],
                vec![0],
                10,
                grown_first_row,
            ),
            (
                "上と下の行を同時に変えると、上の行が押し下げた下の行を、続けて変える（行の順は変わらない）",
                vec![],
                vec![0, 4],
                24,
                vec![
                    (0, [0.0, 0.0, 1.0, h24]),
                    (1, [1.0, 0.0, 3.0, h24]),
                    (2, [0.0, h24, 1.0, h24 + 0.25]),
                    (3, [1.0, h24, 3.0, h24 + 0.25]),
                    (4, [0.0, h24 + 0.25, 1.0, 2.0 * h24 + 0.25]),
                    (5, [1.0, h24 + 0.25, 3.0, 2.0 * h24 + 0.25]),
                    (6, [0.0, 2.0 * h24 + 0.25, 3.0, 2.0 * h24 + 0.5]),
                ],
            ),
        ];
        for (name, preset, targets, size, want) in cases {
            let mut d = three_rows_with_notes();
            for (i, pt) in preset {
                set_size(&mut d, i, pt);
            }
            let before: Vec<[f64; 4]> = d.template.objects.iter().map(|o| o.rect).collect();
            let plan = d.plan_font_size(&targets, size).expect(name);
            let unchanged: Vec<[f64; 4]> = d.template.objects.iter().map(|o| o.rect).collect();
            assert_eq!(
                unchanged, before,
                "{name}: 計画を立てるだけでは、何も変えない"
            );
            d.apply_font_size_plan(plan);
            for (i, o) in d.template.objects.iter().enumerate() {
                let got = o.normalized();
                let expected = want
                    .iter()
                    .find(|(j, _)| *j == i)
                    .map_or(before[i], |(_, r)| *r);
                let expected = [
                    expected[0].min(expected[2]),
                    expected[1].min(expected[3]),
                    expected[0].max(expected[2]),
                    expected[1].max(expected[3]),
                ];
                assert!(
                    got.iter().zip(expected).all(|(g, e)| (g - e).abs() < 1e-9),
                    "{name}: 部品 {i}: {got:?} != {expected:?}"
                );
            }
        }
    }

    #[test]
    fn font_size_plan_keeps_the_line_count_and_leaves_vertical_text_alone() {
        // 2 行ぶんの高さの文字項目は、行数を保つ（14pt で 2 行ぶん）
        let mut d = Document::new(Template::default(), "t", None);
        d.add_caption(
            "長い文字",
            "",
            false,
            [0.0, 0.0, 2.0, (2.0 * 12.0 * 1.1 + 3.0) / 72.0],
        );
        let plan = d.plan_font_size(&[0], 14).unwrap();
        d.apply_font_size_plan(plan);
        let n = d.template.objects[0].normalized();
        assert!(
            (n[3] - (2.0 * 14.0 * 1.1 + 3.0) / 72.0).abs() < 1e-9,
            "2 行ぶん: {n:?}"
        );

        // 縦書きの文字項目は、高さを触らない
        let mut d = three_rows_with_notes();
        for i in [0, 1] {
            let Body::Caption(c) = &mut d.template.objects[i].body else {
                panic!()
            };
            c.fmt[tpl::fmt_off::HORIZONTAL] = 0;
        }
        let before: Vec<[f64; 4]> = d.template.objects.iter().map(|o| o.rect).collect();
        let plan = d.plan_font_size(&[0], 24).unwrap();
        d.apply_font_size_plan(plan);
        let after: Vec<[f64; 4]> = d.template.objects.iter().map(|o| o.rect).collect();
        assert_eq!(after, before);
    }

    #[test]
    fn font_size_plan_refuses_only_when_the_card_bottom_would_be_exceeded_further() {
        let card_h = crate::layout::a4_division(&Template::default().header).1;
        // (名前, 行の上端, 新しい大きさ, 受け付けるか)
        let cases: [(&str, f64, u16, bool); 5] = [
            ("下端に余裕があれば、受け付ける", 0.0, 24, true),
            ("伸ばすと下端を超えるときは、断る", card_h - 0.25, 24, false),
            (
                "ちょうど収まる大きさは、受け付ける",
                card_h - one_line_height(24.0),
                24,
                true,
            ),
            (
                "すでに下端を超えている行でも、縮めるのは受け付ける",
                card_h + 1.0,
                8,
                true,
            ),
            (
                "すでに下端を超えている行を、さらに伸ばすのは断る",
                card_h + 1.0,
                24,
                false,
            ),
        ];
        for (name, top, size, ok) in cases {
            let mut d = Document::new(Template::default(), "t", None);
            d.add_field_row("工種", (0.0, top), 1.0, 2.0, 0.25);
            let r = d.plan_font_size(&[0], size);
            assert_eq!(r.is_ok(), ok, "{name}: {r:?}");
            if let Err(why) = r {
                assert!(why.contains("カードの下端に収まらない"), "{name}: {why}");
            }
        }
    }

    /// 文字の大きさを変える（計画を立て、大きさを書き、計画を当てる。画面の文字サイズの欄と同じ順）
    fn change_size(d: &mut Document, targets: &[usize], pt: u16) -> Result<(), String> {
        let plan = d.plan_font_size(targets, pt)?;
        for &t in targets {
            set_size(d, t, pt);
        }
        d.apply_font_size_plan(plan);
        Ok(())
    }

    #[test]
    fn font_size_plan_does_not_accumulate_height_over_repeated_changes() {
        // 項目名だけを、24 → 12 → 24 → 12 と変える。値は 12pt のまま。そろえた余白を複数行と見誤らない（#70 の指摘）
        let mut d = three_rows_with_notes();
        let (h12, h24) = (one_line_height(12.0), one_line_height(24.0));
        for (pt, want) in [(24, h24), (12, h12), (24, h24), (12, h12)] {
            change_size(&mut d, &[0], pt).expect("受け付ける");
            for i in [0, 1] {
                let n = d.template.objects[i].normalized();
                assert!(
                    ((n[3] - n[1]) - want).abs() < 1e-9,
                    "{pt}pt, 部品 {i}: 高さ {} != {want}",
                    n[3] - n[1]
                );
            }
        }
        // 2 行目は、1 回目の拡大で押し下げられた位置のまま（縮めても戻らず、再拡大でさらに押されない）
        let second = d.template.objects[2].normalized();
        assert!(
            (second[1] - h24).abs() < 1e-9,
            "2 行目の上端: {}",
            second[1]
        );
    }

    #[test]
    fn font_size_plan_refuses_a_new_overflow_even_if_another_part_was_already_outside() {
        let card_h = crate::layout::a4_division(&Template::default().header).1;
        let mut d = Document::new(Template::default(), "t", None);
        // A: カードの中の最下段（12pt）。B: すでにカードの外（48pt。1 行ぶん）
        d.add_caption("A", "", false, [0.0, card_h - 0.225, 1.0, card_h]);
        d.add_caption("B", "", false, [2.0, card_h + 1.0, 3.0, card_h + 1.775]);
        set_size(&mut d, 1, 48);
        // 両方を 24pt に: B は縮むが、A がカードの下端を超えるので断る（別の部品のはみ出しの許可で通さない）
        let both = d.plan_font_size(&[0, 1], 24);
        assert!(both.is_err(), "{both:?}");
        // B だけを縮めるのは、受け付ける
        assert!(d.plan_font_size(&[1], 24).is_ok());
    }

    #[test]
    fn click_select_groups_uses_each_part_once_when_row_heights_differ() {
        // 高さの違う隣り合う枠（0 と 1）、その下に枠 2。一覧の項目は 3 つ、どの部品も 1 つの項目にだけ入る
        let mut d = Document::new(Template::default(), "t", None);
        d.add_caption("字", "", false, [0.0, 0.0, 1.0, 0.25]);
        d.add_caption("字", "", false, [1.0, 0.0, 2.0, 0.75]);
        d.add_caption("字", "", false, [0.0, 1.0, 1.0, 1.25]);
        d.selection.clear();
        let groups: Vec<Vec<usize>> = d.layer_entries().iter().map(LayerEntry::members).collect();
        assert_eq!(groups, vec![vec![0], vec![1], vec![2]]);
        let (none, shift) = (
            ClickMods::default(),
            ClickMods {
                shift: true,
                toggle: false,
            },
        );
        d.click_select_groups(&[0], none, &groups);
        d.click_select_groups(&[2], shift, &groups);
        assert_eq!(
            d.selection,
            [0, 1, 2].into(),
            "起点から、押した項目までの項目すべて"
        );
        d.click_select_groups(&[1], none, &groups);
        d.click_select_groups(&[0], shift, &groups);
        assert_eq!(d.selection, [0, 1].into());
    }

    #[test]
    fn layer_entries_group_rows_and_follow_the_position() {
        use LayerEntry::{Part, Row};
        // (名前, 部品 (種類 'c' = 文字項目 / 'p' = 写真枠, 矩形) を作った順, 一覧の並び)
        type Case = (&'static str, Vec<(char, [f64; 4])>, Vec<LayerEntry>);
        let cases: Vec<Case> = vec![
            (
                "行は、作った順でなく、上から並ぶ",
                vec![
                    ('c', [0.0, 0.5, 1.0, 0.75]),
                    ('c', [1.0, 0.5, 2.0, 0.75]),
                    ('c', [0.0, 0.0, 1.0, 0.25]),
                    ('c', [1.0, 0.0, 2.0, 0.25]),
                ],
                vec![Row(vec![2, 3]), Row(vec![0, 1])],
            ),
            (
                "行の中は、作った順でなく、左から並ぶ",
                vec![
                    ('c', [2.0, 0.0, 3.0, 0.25]),
                    ('c', [1.0, 0.0, 2.0, 0.25]),
                    ('c', [0.0, 0.0, 1.0, 0.25]),
                ],
                vec![Row(vec![2, 1, 0])],
            ),
            (
                "写真枠は、位置の順で、行とは別の項目",
                vec![
                    ('c', [3.0, 0.0, 4.0, 0.25]),
                    ('c', [4.0, 0.0, 5.0, 0.25]),
                    ('p', [0.0, 0.0, 2.0, 2.0]),
                    ('p', [0.0, 3.0, 2.0, 4.0]),
                ],
                vec![Part(2), Row(vec![0, 1]), Part(3)],
            ),
            (
                "隙間のある文字は、別々の項目",
                vec![('c', [0.0, 0.0, 1.0, 0.25]), ('c', [3.0, 0.0, 4.0, 0.25])],
                vec![Part(0), Part(1)],
            ),
            (
                "1 つだけの文字は、単独の項目",
                vec![('c', [0.0, 0.0, 1.0, 0.25])],
                vec![Part(0)],
            ),
            (
                "高さの違う隣り合う文字は、どちらの部品も 1 つの項目にだけ入る（#69 の指摘）",
                vec![('c', [0.0, 0.0, 1.0, 0.25]), ('c', [1.0, 0.0, 2.0, 0.75])],
                vec![Part(0), Part(1)],
            ),
            (
                "高い枠が、上下 2 つの行に接しても、どの部品も 1 つの項目にだけ入る",
                vec![
                    ('c', [0.0, 0.0, 1.0, 0.25]),
                    ('c', [0.0, 0.25, 1.0, 0.5]),
                    ('c', [1.0, 0.0, 2.0, 0.5]),
                ],
                vec![Row(vec![0, 2]), Part(1)],
            ),
            (
                "上端が少しずれていても、同じ行（行の高さの中に収まる）",
                vec![('c', [0.0, 0.0, 1.0, 0.25]), ('c', [1.0, 0.01, 2.0, 0.26])],
                vec![Row(vec![0, 1])],
            ),
        ];
        for (name, parts, want) in cases {
            let mut d = Document::new(Template::default(), "t", None);
            for (kind, rect) in parts {
                if kind == 'p' {
                    d.add_picture(rect);
                } else {
                    d.add_caption("字", "", false, rect);
                }
            }
            let got = d.layer_entries();
            assert_eq!(got, want, "{name}");
            // どの部品も、ちょうど 1 つの項目に入る（範囲選択が、一覧の項目を一意に決められる）
            let mut all: Vec<usize> = got.iter().flat_map(LayerEntry::members).collect();
            all.sort_unstable();
            let n = d.template.objects.len();
            assert_eq!(all, (0..n).collect::<Vec<_>>(), "{name}: 部品の重複・漏れ");
        }
    }

    #[test]
    fn click_select_follows_the_list_like_a_file_manager() {
        // (名前, 並び, クリック列 (番号, Shift, Ctrl), 最後の選択)
        type Click = (usize, bool, bool);
        type Case = (&'static str, [usize; 5], Vec<Click>, Vec<usize>);
        let desc = [4, 3, 2, 1, 0]; // 一覧は前面（大きい番号）から並ぶ
        let cases: Vec<Case> = vec![
            (
                "ふつうのクリックは、その部品だけ",
                desc,
                vec![(2, false, false)],
                vec![2],
            ),
            (
                "Shift で、起点から範囲を選ぶ",
                desc,
                vec![(1, false, false), (3, true, false)],
                vec![1, 2, 3],
            ),
            (
                "Shift は、起点より前にも伸ばせる",
                desc,
                vec![(3, false, false), (1, true, false)],
                vec![1, 2, 3],
            ),
            (
                "Shift をもう一度押すと、起点は動かず範囲だけ変わる",
                desc,
                vec![(1, false, false), (3, true, false), (2, true, false)],
                vec![1, 2],
            ),
            (
                "Ctrl で、選択に加える",
                desc,
                vec![(0, false, false), (2, false, true)],
                vec![0, 2],
            ),
            (
                "Ctrl をもう一度押すと、外れる",
                desc,
                vec![(0, false, false), (2, false, true), (2, false, true)],
                vec![0],
            ),
            (
                "Ctrl+Shift で、範囲を選択に加える（起点は Ctrl で押した部品）",
                desc,
                vec![(0, false, false), (3, false, true), (1, true, true)],
                vec![0, 1, 2, 3],
            ),
            (
                "Ctrl で押した部品が、次の Shift の起点になる",
                desc,
                vec![(1, false, false), (3, false, true), (0, true, false)],
                vec![0, 1, 2, 3],
            ),
            (
                "起点がないときの Shift は、ふつうのクリック",
                desc,
                vec![(2, true, false)],
                vec![2],
            ),
            (
                "起点がないときの Ctrl+Shift は、Ctrl と同じ",
                desc,
                vec![(2, true, true)],
                vec![2],
            ),
            (
                "範囲は、番号順でなく一覧の並びで数える",
                [0, 2, 1, 4, 3],
                vec![(0, false, false), (4, true, false)],
                vec![0, 1, 2, 4],
            ),
        ];
        for (name, order, clicks, want) in cases {
            let mut d = doc_with_five();
            for (i, shift, toggle) in clicks {
                click_order(&mut d, i, ClickMods { shift, toggle }, &order);
            }
            let got: Vec<usize> = d.selection.iter().copied().collect();
            assert_eq!(got, want, "{name}");
        }
    }

    #[test]
    fn click_select_ignores_a_part_that_is_not_in_the_list() {
        let mut d = doc_with_five();
        click_order(&mut d, 1, ClickMods::default(), &[4, 3, 2, 1, 0]);
        click_order(&mut d, 9, ClickMods::default(), &[4, 3, 2, 1, 0]);
        assert_eq!(d.selection, [1].into());
    }

    #[test]
    fn click_select_forgets_a_stale_anchor() {
        let order = [4, 3, 2, 1, 0];
        let shift = ClickMods {
            shift: true,
            toggle: false,
        };
        // 起点が選択から外れた（画面など、ほかの操作で選択が変わった）あとの Shift は、ふつうのクリック
        let mut d = doc_with_five();
        click_order(&mut d, 1, ClickMods::default(), &order);
        d.selection = [4].into();
        click_order(&mut d, 3, shift, &order);
        assert_eq!(d.selection, [3].into(), "選択から外れた起点");

        // 部品の番号がずれる操作のあとは、起点が選択に含まれていても使わない
        type Op = (&'static str, fn(&mut Document));
        let ops: [Op; 4] = [
            ("重ね順の変更", |d| d.reorder(true)),
            ("削除", |d| {
                d.delete_selected();
            }),
            ("元に戻す", |d| {
                d.add_caption("新", "", false, [2.0, 0.0, 3.0, 0.25]);
                d.undo();
            }),
            ("やり直し", |d| {
                d.add_caption("新", "", false, [2.0, 0.0, 3.0, 0.25]);
                d.undo();
                d.redo();
            }),
        ];
        for (name, op) in ops {
            let mut d = doc_with_five();
            click_order(&mut d, 2, ClickMods::default(), &order);
            op(&mut d);
            d.select_all();
            let last = d.template.objects.len() - 1;
            let order: Vec<usize> = (0..=last).rev().collect();
            click_order(&mut d, last, shift, &order);
            assert_eq!(d.selection, [last].into(), "{name}");
        }
    }

    #[test]
    fn add_row_below_pushes_down_only_the_parts_it_would_overlap() {
        // 行は x 0〜2 in、y 0〜0.25 in（足す行は y 0.25〜0.5）。置いた部品（矩形）と、それぞれが下がる量
        type Case = (&'static str, Vec<[f64; 4]>, Vec<f64>);
        let cases: Vec<Case> = vec![
            (
                "すぐ下に接している（隙間なし）",
                vec![[0.0, 0.25, 2.0, 0.5]],
                vec![0.25],
            ),
            (
                "隙間が足りない（0.05 in）",
                vec![[0.0, 0.3, 2.0, 0.55]],
                vec![0.2],
            ),
            (
                "足す行の下端にちょうど接する",
                vec![[0.0, 0.5, 2.0, 0.75]],
                vec![0.0],
            ),
            (
                "離れた真下（隙間が十分）",
                vec![[0.0, 1.0, 2.0, 1.25]],
                vec![0.0],
            ),
            ("左右が一部重なる", vec![[1.5, 0.25, 3.0, 0.5]], vec![0.25]),
            ("横に並ぶ別の列", vec![[3.0, 0.25, 4.0, 0.5]], vec![0.0]),
            (
                "右端がちょうど接するだけ",
                vec![[2.0, 0.25, 3.0, 0.5]],
                vec![0.0],
            ),
            ("行と同じ高さにある", vec![[3.0, 0.0, 4.0, 0.25]], vec![0.0]),
            (
                "押された部品が、さらに下の部品に重なる（連鎖）",
                vec![[0.0, 0.3, 2.0, 0.55], [0.0, 0.55, 2.0, 0.8]],
                vec![0.2, 0.2],
            ),
            (
                "押された部品の下に隙間があれば、連鎖が止まる",
                vec![[0.0, 0.3, 2.0, 0.55], [0.0, 0.9, 2.0, 1.15]],
                vec![0.2, 0.0],
            ),
            (
                "連鎖は、左右が重なる部品にだけ伝わる",
                vec![
                    [0.0, 0.3, 1.0, 0.55],
                    [0.5, 0.55, 3.0, 0.8],
                    [3.0, 0.55, 4.0, 0.8],
                ],
                vec![0.2, 0.2, 0.0],
            ),
        ];
        for (name, rects, shifts) in cases {
            let mut d = Document::new(Template::default(), "t", None);
            let (a, b) = d.add_field_row("工種", (0.0, 0.0), 0.5, 1.5, 0.25);
            let others: Vec<usize> = rects
                .iter()
                .map(|r| d.add_caption("別", "", false, *r))
                .collect();
            d.selection = [a, b].into();
            d.undo.clear();
            assert!(d.add_row_below(), "{name}: {:?}", d.notice);
            for ((&i, r), by) in others.iter().zip(&rects).zip(&shifts) {
                let got = d.template.objects[i].rect;
                let want = [r[0], r[1] + by, r[2], r[3] + by];
                assert!(
                    got.iter().zip(want).all(|(g, w)| (g - w).abs() < 1e-9),
                    "{name}: {got:?} != {want:?}"
                );
            }
            // 足した行は、元の行の真下に入る
            assert_eq!(d.template.objects[others.len() + 2].rect[1], 0.25, "{name}");
            // 「元に戻す」1 回で、押し下げも含めて戻る
            d.undo();
            for (&i, r) in others.iter().zip(&rects) {
                assert_eq!(d.template.objects[i].rect, *r, "{name}");
            }
            assert!(!d.can_undo(), "{name}");
        }
    }

    #[test]
    fn add_row_below_keeps_the_pushed_parts_from_overlapping_each_other() {
        // 選んだ行は y 0〜0.5 in（足す行は y 0.5〜1.0）。高さの違う部品が続くとき、押された部品どうしも重ならない
        type Case = (&'static str, Vec<[f64; 4]>, Vec<f64>);
        let cases: Vec<Case> = vec![
            (
                "高さの違う 2 つが続く（A は足す行に押され、B は押された A の下へ）",
                vec![[0.0, 0.5, 2.0, 0.6], [0.0, 0.6, 2.0, 0.7]],
                vec![0.5, 0.5],
            ),
            (
                "高さの違う 3 つが続く",
                vec![
                    [0.0, 0.5, 2.0, 0.6],
                    [0.0, 0.6, 2.0, 0.75],
                    [0.0, 0.75, 2.0, 0.8],
                ],
                vec![0.5, 0.5, 0.5],
            ),
            (
                "続く 2 つの間に隙間がある（B は足す行を避けたあと、押された A も避ける）",
                vec![[0.0, 0.5, 2.0, 0.6], [0.0, 0.65, 2.0, 0.7]],
                vec![0.5, 0.45],
            ),
            (
                "押された部品が、離れていた下の部品に重なる",
                vec![[0.0, 0.5, 2.0, 0.6], [0.0, 1.05, 2.0, 1.3]],
                vec![0.5, 0.05],
            ),
            (
                "押された幅の広い部品が、横にずれた下の部品に重なる",
                vec![
                    [0.0, 0.5, 1.0, 0.6],
                    [0.5, 0.6, 3.0, 0.7],
                    [2.0, 1.0, 3.0, 1.2],
                ],
                vec![0.5, 0.5, 0.2],
            ),
        ];
        for (name, rects, shifts) in cases {
            let mut d = Document::new(Template::default(), "t", None);
            let (a, b) = d.add_field_row("工種", (0.0, 0.0), 0.5, 1.5, 0.5);
            let others: Vec<usize> = rects
                .iter()
                .map(|r| d.add_caption("別", "", false, *r))
                .collect();
            d.selection = [a, b].into();
            d.undo.clear();
            assert!(d.add_row_below(), "{name}: {:?}", d.notice);
            for ((&i, r), by) in others.iter().zip(&rects).zip(&shifts) {
                let got = d.template.objects[i].rect;
                let want = [r[0], r[1] + by, r[2], r[3] + by];
                assert!(
                    got.iter().zip(want).all(|(g, w)| (g - w).abs() < 1e-9),
                    "{name}: {got:?} != {want:?}"
                );
            }
            // 足した行と、動かした部品のどの 2 つも重ならない
            let after: Vec<[f64; 4]> = (others[0]..d.template.objects.len())
                .filter(|i| !(*i == a || *i == b))
                .map(|i| d.template.objects[i].normalized())
                .collect();
            for (m, p) in after.iter().enumerate() {
                for q in &after[m + 1..] {
                    let overlap = p[2].min(q[2]) - p[0].max(q[0]) > 1e-6
                        && p[3].min(q[3]) - p[1].max(q[1]) > 1e-6;
                    assert!(!overlap, "{name}: {p:?} と {q:?} が重なる");
                }
            }
        }
    }

    #[test]
    fn add_row_below_refuses_when_the_card_bottom_would_be_exceeded() {
        let card_h = crate::layout::a4_division(&Template::default().header).1;
        // (選んだ行の上端, 下の部品の (上端, 下端), 追加できるか)
        type Case = (f64, Option<(f64, f64)>, bool);
        let cases: [Case; 6] = [
            (0.0, None, true),
            // 足した行の下端が、カードの下端にちょうど届く
            (card_h - 0.5, None, true),
            // 足した行が、カードの下端を超える
            (card_h - 0.25, None, false),
            // 下の部品が足した行に重なり、押し下げるとカードの下端を超える
            (0.0, Some((0.25, card_h)), false),
            // 押し下げた部品が、カードの下端にちょうど届く
            (0.0, Some((0.25, card_h - 0.25)), true),
            // 下端の近くにあっても、足した行と重ならない（隙間が足りる）部品は動かさないので、追加できる
            (0.0, Some((card_h - 0.25, card_h)), true),
        ];
        for (top, below, ok) in cases {
            let mut d = Document::new(Template::default(), "t", None);
            let (a, b) = d.add_field_row("工種", (0.0, top), 0.5, 1.5, 0.25);
            if let Some((y0, y1)) = below {
                d.add_caption("下", "", false, [0.0, y0, 2.0, y1]);
            }
            d.selection = [a, b].into();
            d.undo.clear();
            let before: Vec<[f64; 4]> = d.template.objects.iter().map(|o| o.rect).collect();
            let label = format!("top={top} below={below:?}");
            assert_eq!(d.add_row_below(), ok, "{label}");
            if ok {
                assert!(d.notice.is_none(), "{label}");
                assert!(d.can_undo(), "{label}");
            } else {
                // 何も変えず、「元に戻す」の履歴も積まず、理由を伝える
                let after: Vec<[f64; 4]> = d.template.objects.iter().map(|o| o.rect).collect();
                assert_eq!(after, before, "{label}");
                assert_eq!(d.selection, [a, b].into(), "{label}");
                assert!(!d.can_undo(), "{label}");
                let msg = d.notice.as_deref().expect("理由が入る");
                assert!(msg.contains("カードの下端に収まらない"), "{label}: {msg}");
            }
        }
    }

    #[test]
    fn add_row_below_with_one_caption_takes_the_whole_row() {
        let mut d = Document::new(Template::default(), "t", None);
        let (label, _value) = d.add_field_row("工種", (1.0, 1.0), 0.5, 1.5, 0.25);
        // 同じ高さでも、隙間のある別の文字（左の注記）は行に含めない
        d.add_caption("注記", "", false, [0.0, 1.0, 0.8, 1.25]);
        d.selection = [label].into();
        assert!(d.add_row_below());
        // 項目名だけを選んでいても、項目名と項目値の 2 つが足される
        assert_eq!(d.template.objects.len(), 5);
        assert_eq!(d.selection.len(), 2);
        let rects: Vec<[f64; 4]> = d
            .selection
            .iter()
            .map(|&i| d.template.objects[i].rect)
            .collect();
        assert_eq!(rects, [[1.0, 1.25, 1.5, 1.5], [1.5, 1.25, 3.0, 1.5]]);
    }

    #[test]
    fn table_presets_use_known_fields_without_duplicates_in_a_row() {
        for (name, fields) in TABLE_PRESETS {
            assert!(!fields.is_empty(), "{name}");
            for f in *fields {
                assert!(KNOWN_FIELDS.contains(f), "{name}: {f}");
            }
            let set: BTreeSet<_> = fields.iter().collect();
            assert_eq!(set.len(), fields.len(), "{name}");
        }
    }

    #[test]
    fn add_field_table_splits_the_rect_evenly_and_undoes_in_one_step() {
        let mut d = Document::new(Template::default(), "t", None);
        let fields: Vec<String> = ["工種", "種別", "写真タイトル"]
            .iter()
            .map(|f| f.to_string())
            .collect();
        d.add_field_table(&fields, [1.0, 2.0, 4.0, 3.5], 0.4);
        assert_eq!(d.template.objects.len(), 6);
        // 1 行 0.5 in。項目名の列は幅 3 in の 40% = 1.2 in
        let rects: Vec<[f64; 4]> = d.template.objects.iter().map(|o| o.rect).collect();
        let near = |a: [f64; 4], b: [f64; 4]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-9);
        assert!(near(rects[0], [1.0, 2.0, 2.2, 2.5]));
        assert!(near(rects[1], [2.2, 2.0, 4.0, 2.5]));
        assert!(near(rects[2], [1.0, 2.5, 2.2, 3.0]));
        assert!(near(rects[5], [2.2, 3.0, 4.0, 3.5]));
        let names: Vec<String> = d
            .template
            .objects
            .iter()
            .filter_map(|o| match &o.body {
                Body::Caption(c) if c.is_value_cell() => Some(c.field.to_string_lossy()),
                _ => None,
            })
            .collect();
        assert_eq!(names, ["工種", "種別", "写真タイトル"]);
        // 足した部品がぜんぶ選ばれ、元に戻すのは 1 回
        assert_eq!(d.selection, (0..6).collect());
        d.undo();
        assert!(d.template.objects.is_empty());
        assert!(!d.can_undo());
    }

    fn table_doc(fields: &[&str]) -> Document {
        let mut d = Document::new(Template::default(), "t", None);
        let fields: Vec<String> = fields.iter().map(|f| f.to_string()).collect();
        // 1 行 0.5 in、項目名の列は 1.2 in（40%）
        d.add_field_table(
            &fields,
            [1.0, 2.0, 4.0, 2.0 + 0.5 * fields.len() as f64],
            0.4,
        );
        d.selection.clear();
        d
    }

    fn caption_of(d: &Document, i: usize) -> &CaptionBody {
        match &d.template.objects[i].body {
            Body::Caption(c) => c,
            _ => panic!("{i} は文字項目ではない"),
        }
    }

    fn near(a: [f64; 4], b: [f64; 4]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-9)
    }

    #[test]
    fn rows_for_fields_inherits_origins_once_per_matching_row() {
        let prev = vec![
            TableRow {
                field: "工種".into(),
                origin: Some(0),
            },
            TableRow {
                field: "工種".into(),
                origin: Some(1),
            },
            TableRow::new("種別"),
        ];
        let rows = rows_for_fields(&["種別", "工種", "工種", "工種"], &prev);
        let origins: Vec<Option<usize>> = rows.iter().map(|r| r.origin).collect();
        assert_eq!(origins, [None, Some(0), Some(1), None]);
    }

    #[test]
    fn replace_table_keeps_each_duplicate_field_row_by_origin() {
        let mut d = table_doc(&["工種", "工種"]);
        // 同じ項目の 2 行に、別々の自由見出しと書式を付ける
        let Body::Caption(c) = &mut d.template.objects[0].body else {
            unreachable!()
        };
        c.text = SjisString::from_str("上の見出し");
        let Body::Caption(c) = &mut d.template.objects[2].body else {
            unreachable!()
        };
        c.text = SjisString::from_str("下の見出し");
        c.fmt[0] ^= 0xff;
        let lower_fmt = c.fmt;
        let region = d.table_region_at(0).expect("表組");
        // 並べ替えて 1 行足す
        let mut rows = region.edit_rows();
        rows.swap(0, 1);
        rows.push(TableRow::new("工種"));
        assert!(d.replace_table_region(&region, &rows, None));
        let region = d.table_region_at(0).expect("表組");
        let texts: Vec<String> = region
            .rows
            .iter()
            .map(|&(l, _)| caption_of(&d, l).text.to_string_lossy())
            .collect();
        assert_eq!(texts, ["下の見出し", "上の見出し", "工種"]);
        assert_eq!(caption_of(&d, region.rows[0].0).fmt, lower_fmt);
        // 行を消しても、残った行は自分の見出しを保つ
        let mut rows = region.edit_rows();
        rows.remove(0);
        assert!(d.replace_table_region(&region, &rows, None));
        let region = d.table_region_at(0).expect("表組");
        let texts: Vec<String> = region
            .rows
            .iter()
            .map(|&(l, _)| caption_of(&d, l).text.to_string_lossy())
            .collect();
        assert_eq!(texts, ["上の見出し", "工種"]);
    }

    #[test]
    fn replace_table_changing_field_follows_fixed_label_but_protects_free_text() {
        let mut d = table_doc(&["工種", "種別"]);
        let Body::Caption(c) = &mut d.template.objects[2].body else {
            unreachable!()
        };
        c.text = SjisString::from_str("自由な見出し");
        let region = d.table_region_at(0).expect("表組");
        let rows = rows_for_fields(&["細別", "測点"], &[])
            .into_iter()
            .zip(region.edit_rows())
            .map(|(new, old)| TableRow {
                field: new.field,
                origin: old.origin,
            })
            .collect::<Vec<_>>();
        assert!(d.replace_table_region(&region, &rows, None));
        assert_eq!(caption_of(&d, 0).text.to_string_lossy(), "細別");
        assert_eq!(caption_of(&d, 1).field.to_string_lossy(), "細別");
        assert_eq!(caption_of(&d, 2).text.to_string_lossy(), "自由な見出し");
        assert_eq!(caption_of(&d, 2).field.to_string_lossy(), "測点");
    }

    #[test]
    fn replace_table_keeps_column_positions_unless_ratio_is_edited() {
        let mut d = table_doc(&["工種", "種別"]);
        // 列境界ドラッグ相当: 項目名の列を 70% にする（編集欄の範囲 10〜60% の外）
        for (l, r) in [(0, 1), (2, 3)] {
            d.template.objects[l].rect[2] = 3.1;
            d.template.objects[r].rect[0] = 3.1;
        }
        let region = d.table_region_at(0).expect("表組");
        assert_eq!(region.label_pct, 70);
        let mut rows = region.edit_rows();
        rows.push(TableRow::new("細別"));
        assert!(d.replace_table_region(&region, &rows, None));
        for i in [0, 2, 4] {
            assert!(
                (d.template.objects[i].normalized()[2] - 3.1).abs() < 1e-9,
                "{i}"
            );
            assert!((d.template.objects[i + 1].normalized()[0] - 3.1).abs() < 1e-9);
        }
        // 割合を編集したら、その割合で揃える
        let region = d.table_region_at(0).expect("表組");
        assert!(d.replace_table_region(&region, &region.edit_rows(), Some(0.5)));
        assert!((d.template.objects[0].normalized()[2] - 2.5).abs() < 1e-9);
        assert!((d.template.objects[5].normalized()[0] - 2.5).abs() < 1e-9);
    }

    #[test]
    fn replace_table_without_structural_change_keeps_row_heights() {
        let mut d = table_doc(&["工種", "種別"]);
        // 1 行目だけ高さを変える（下の行は上に詰めて接したまま）
        for i in [0, 1] {
            d.template.objects[i].rect[3] = 2.3;
        }
        for i in [2, 3] {
            d.template.objects[i].rect[1] = 2.3;
        }
        let before: Vec<[f64; 4]> = d.template.objects.iter().map(|o| o.rect).collect();
        let region = d.table_region_at(0).expect("表組");
        assert!(d.replace_table_region(&region, &region.edit_rows(), None));
        let after: Vec<[f64; 4]> = d.template.objects.iter().map(|o| o.rect).collect();
        assert!(before.iter().zip(&after).all(|(a, b)| near(*a, *b)));
    }

    #[test]
    fn replace_table_preserves_stacking_relative_to_other_objects() {
        let mut d = table_doc(&["工種", "種別"]);
        // 0,1 = 1 行目 / 2 = 写真枠 / 3,4 = 2 行目（写真枠より前面）
        d.add_picture([0.5, 1.5, 4.5, 4.0]);
        let pic = d.template.objects.remove(4);
        d.template.objects.insert(2, pic);
        d.selection.clear();
        let region = d.table_region_at(0).expect("表組");
        assert_eq!(region.rows, [(0, 1), (3, 4)]);
        // 列幅を変え、行も 1 つ足す
        let mut rows = region.edit_rows();
        rows.push(TableRow::new("細別"));
        assert!(d.replace_table_region(&region, &rows, Some(0.3)));
        assert!(matches!(d.template.objects[2].body, Body::Picture(_)));
        let fields: Vec<String> = [0, 3, 5]
            .iter()
            .map(|&i| caption_of(&d, i).field.to_string_lossy())
            .collect();
        // 下段は写真枠より前面のまま。足した行は表組の最前面のすぐ後ろ
        assert_eq!(fields, ["工種", "種別", "細別"]);
        assert_eq!(d.selection, [0, 1, 3, 4, 5, 6].into());
        d.undo();
        assert_eq!(d.template.objects.len(), 5);
        assert!(matches!(d.template.objects[2].body, Body::Picture(_)));
    }

    #[test]
    fn table_region_rejects_overlapping_duplicate_label() {
        let mut d = table_doc(&["工種", "種別"]);
        // 1 行目の項目名と同じ項目・位置の項目名を重ねる
        let dup = d.template.objects[0].clone();
        d.template.objects.push(dup);
        assert_eq!(d.table_region_at(0), None);
        assert_eq!(d.table_region_at(3), None);
    }

    #[test]
    fn table_region_rejects_vertically_overlapping_rows() {
        let mut d = table_doc(&["工種", "種別"]);
        // 2 行目と同じ位置に、もう 1 組の行を重ねる（別の項目値なので値の重複には当たらない）
        let (l, r) = (d.template.objects[2].clone(), d.template.objects[3].clone());
        d.template.objects.push(l);
        d.template.objects.push(r);
        assert_eq!(d.table_region_at(0), None);
        // 少しずらして縦に重ねても同じ（重なった行は自分の項目値と組になる）
        for i in [4, 5] {
            d.template.objects[i].rect[1] += 0.3;
            d.template.objects[i].rect[3] += 0.3;
        }
        assert_eq!(d.table_region_at(0), None);
    }

    #[test]
    fn replace_table_rejects_stale_region() {
        let mut d = table_doc(&["工種", "種別"]);
        let region = d.table_region_at(0).expect("表組");
        d.template.objects.remove(3);
        assert!(!d.replace_table_region(&region, &region.edit_rows(), None));
        assert_eq!(d.template.objects.len(), 3);
        // 「元に戻す」の段は積まれていない（表組を置いた 1 段だけ）
        d.undo();
        assert!(d.template.objects.is_empty());
        assert!(!d.can_undo());
    }

    #[test]
    fn replace_table_opened_from_lower_row_applies_with_slightly_shifted_divider() {
        // 幅 3 in の 2 行。上段の境界は左端から 1.20 in、下段は 1.23 in（差は検出許容の 1 mm 以内）
        let mut d = table_doc(&["工種", "種別"]);
        d.template.objects[2].rect[2] = 2.23;
        d.template.objects[3].rect[0] = 2.23;
        let from_upper = d.table_region_at(0).expect("上段から");
        let from_lower = d.table_region_at(2).expect("下段から");
        assert_ne!(from_upper.label_pct, from_lower.label_pct);
        assert!(d.replace_table_region(&from_lower, &from_lower.edit_rows(), None));
        assert!(near(d.template.objects[2].rect, [1.0, 2.5, 2.23, 3.0]));
        assert!(near(d.template.objects[3].rect, [2.23, 2.5, 4.0, 3.0]));
    }

    #[test]
    fn table_region_rejects_overlapping_duplicate_value() {
        let mut d = table_doc(&["工種", "種別"]);
        // 1 行目の項目値と同じ項目・位置の項目値を重ねる（項目名から見て組の相手を決められない）
        let dup = d.template.objects[1].clone();
        d.template.objects.push(dup);
        for i in 0..d.template.objects.len() {
            assert_eq!(d.table_region_at(i), None, "{i} から開いた");
        }
    }

    #[test]
    fn replace_table_keeps_field_bytes_of_unchanged_rows() {
        let mut d = table_doc(&["工種", "種別"]);
        // CP932 に再エンコードすると変わるバイト列（NEC 選定 IBM 拡張の FA 4A、末尾の不完全な 81）
        let raw = [vec![0xFA, 0x4A], vec![0x8D, 0x48, 0x81]];
        for (row, bytes) in raw.iter().enumerate() {
            for i in [row * 2, row * 2 + 1] {
                if let Body::Caption(c) = &mut d.template.objects[i].body {
                    c.field = SjisString(bytes.clone());
                }
            }
        }
        let region = d.table_region_at(0).expect("表組");
        let mut rows = region.edit_rows();
        rows.push(TableRow::new("細別"));
        assert!(d.replace_table_region(&region, &rows, Some(0.5)));
        for (row, bytes) in raw.iter().enumerate() {
            assert_eq!(&caption_of(&d, row * 2).field.0, bytes);
            assert_eq!(&caption_of(&d, row * 2 + 1).field.0, bytes);
        }
        // 項目を変えた行だけ、新しい項目で書き直す
        let region = d.table_region_at(0).expect("表組");
        let mut rows = region.edit_rows();
        rows[0].field = "種別".into();
        assert!(d.replace_table_region(&region, &rows, None));
        assert_eq!(caption_of(&d, 0).field.to_string_lossy(), "種別");
        assert_eq!(caption_of(&d, 1).field.to_string_lossy(), "種別");
        assert_eq!(&caption_of(&d, 2).field.0, &raw[1]);
    }

    #[test]
    fn add_field_table_without_fields_does_nothing() {
        let mut d = Document::new(Template::default(), "t", None);
        d.add_field_table(&[], [0.0, 0.0, 1.0, 1.0], 0.3);
        assert!(d.template.objects.is_empty());
        assert!(!d.can_undo());
    }

    #[test]
    fn align_table_columns_follows_the_top_row() {
        let mut d = Document::new(Template::default(), "t", None);
        let fields: Vec<String> = ["工種", "種別", "細別"]
            .iter()
            .map(|f| f.to_string())
            .collect();
        d.add_field_table(&fields, [0.0, 0.0, 3.0, 1.5], 0.4);
        // 2 行目と 3 行目の区切りを、手で動かしてずらす
        d.template.objects[2].rect[2] = 0.9;
        d.template.objects[3].rect[0] = 0.9;
        d.template.objects[4].rect[2] = 1.7;
        d.template.objects[5].rect[0] = 1.7;
        d.select_all();
        d.undo.clear();
        assert!(d.align_table_columns());
        // 1 行目（項目名 0〜1.2、項目値 1.2〜3.0）にそろう
        let xs: Vec<(f64, f64)> = d
            .template
            .objects
            .iter()
            .map(|o| (o.rect[0], o.rect[2]))
            .collect();
        let near =
            |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9;
        for pair in xs.chunks(2) {
            assert!(near(pair[0], (0.0, 1.2)), "{pair:?}");
            assert!(near(pair[1], (1.2, 3.0)), "{pair:?}");
        }
        // 縦の位置・高さは動かない
        assert_eq!(d.template.objects[2].rect[1], 0.5);
        // 1 回で元に戻る
        d.undo();
        assert_eq!(d.template.objects[2].rect[2], 0.9);
        assert!(!d.can_undo());
    }

    #[test]
    fn align_table_columns_skips_rows_with_a_different_column_count_and_noops() {
        let mut d = Document::new(Template::default(), "t", None);
        d.add_field_row("工種", (0.0, 0.0), 0.5, 1.5, 0.25);
        d.add_field_row("種別", (0.0, 0.25), 0.8, 1.2, 0.25);
        // 3 列の行は、列の数が違うので対象外
        d.add_caption("a", "", false, [0.0, 0.5, 0.5, 0.75]);
        d.add_caption("b", "", false, [0.5, 0.5, 1.0, 0.75]);
        d.add_caption("c", "", false, [1.0, 0.5, 2.0, 0.75]);
        d.select_all();
        assert!(d.align_table_columns());
        assert_eq!(d.template.objects[2].rect[0..4], [0.0, 0.25, 0.5, 0.5]);
        assert_eq!(d.template.objects[3].rect[0..4], [0.5, 0.25, 2.0, 0.5]);
        assert_eq!(d.template.objects[5].rect[2], 1.0);
        // すでにそろっていれば、何もせず「元に戻す」の履歴も積まない
        d.undo.clear();
        assert!(!d.align_table_columns());
        assert!(!d.can_undo());
        // 列が 2 つ以上の行が無い・1 つしか選んでいないときも、何もしない
        d.selection = [4].into();
        assert!(!d.align_table_columns());
        d.selection.clear();
        assert!(!d.align_table_columns());
    }
    #[test]
    fn delete_copy_and_paste() {
        let mut d = doc_with(3);
        d.selection = [0, 2].into();
        let copied = d.copy_selected();
        assert_eq!(copied.len(), 2);
        assert_eq!(d.delete_selected(), 2);
        assert_eq!(d.template.objects.len(), 1);
        assert!(d.selection.is_empty());
        assert_eq!(d.delete_selected(), 0, "選択なしでは何も消えない");
        let before = d.template.objects.len();
        d.paste(&[], 0.1);
        assert_eq!(d.template.objects.len(), before, "空の貼り付けは何もしない");
        d.paste(&copied, 0.5);
        assert_eq!(d.template.objects.len(), 3);
        assert_eq!(d.selection, [1, 2].into());
        let r = d.template.objects[1].rect;
        assert!((r[0] - (copied[0].rect[0] + 0.5)).abs() < 1e-9);
        assert!((r[3] - (copied[0].rect[3] + 0.5)).abs() < 1e-9);
    }

    #[test]
    fn move_selected_with_nothing_selected_is_noop() {
        let mut d = clean_doc(2);
        d.move_selected(1.0, 1.0, None);
        assert!(!d.dirty && !d.can_undo());
    }

    // ----- 配置 -----

    #[test]
    fn align_every_direction() {
        // 3 個: x = 0, 1, 2 / 幅 0.5 / 高さ 0.2, 0.3, 0.4
        let cases = [
            (Align::Left, 0usize, 0.0),
            (Align::Right, 2, 2.5),
            (Align::Top, 1, 0.0),
            (Align::Bottom, 3, 0.4),
        ];
        for (how, edge, expected) in cases {
            let mut d = doc_with(3);
            d.select_all();
            d.align(how);
            for o in &d.template.objects {
                assert!((o.normalized()[edge] - expected).abs() < 1e-9, "{how:?}");
            }
        }
        let mut d = doc_with(3);
        d.select_all();
        d.align(Align::CenterH);
        for o in &d.template.objects {
            let n = o.normalized();
            assert!(((n[0] + n[2]) / 2.0 - 1.25).abs() < 1e-9);
        }
        d.align(Align::CenterV);
        for o in &d.template.objects {
            let n = o.normalized();
            assert!(((n[1] + n[3]) / 2.0 - 0.2).abs() < 1e-9);
        }
    }

    #[test]
    fn align_to_card_center_works_for_a_single_object() {
        let mut d = clean_doc(1);
        d.select_all();
        let frame = crate::layout::card_frame(&d.template);
        d.align(Align::CardCenterH);
        d.align(Align::CardCenterV);
        let n = d.template.objects[0].normalized();
        assert!(((n[0] + n[2]) / 2.0 - frame.width / 2.0).abs() < 1e-9);
        assert!(((n[1] + n[3]) / 2.0 - frame.height / 2.0).abs() < 1e-9);
        // 1 個では他の揃えは何もしない
        let mut d = clean_doc(1);
        d.select_all();
        d.align(Align::Left);
        assert!(!d.dirty);
    }

    #[test]
    fn distribute_needs_three_and_works_vertically() {
        let mut d = clean_doc(2);
        d.select_all();
        d.distribute(true);
        assert!(!d.dirty, "2 個では何もしない");
        let mut d = doc_with(3);
        d.template.objects[1].rect = [0.0, 0.5, 0.5, 0.6];
        d.template.objects[2].rect = [0.0, 2.0, 0.5, 2.3];
        d.template.objects[0].rect = [0.0, 0.0, 0.5, 0.2];
        d.select_all();
        d.distribute(false);
        let n: Vec<_> = d.template.objects.iter().map(Object::normalized).collect();
        assert!(((n[1][1] - n[0][3]) - (n[2][1] - n[1][3])).abs() < 1e-9);
    }

    #[test]
    fn match_size_uses_first_selected() {
        let mut d = doc_with(3);
        d.template.objects[0].rect = [0.0, 0.0, 2.0, 1.0];
        d.selection = [0, 1, 2].into();
        d.match_size(true, false);
        for o in &d.template.objects {
            let n = o.normalized();
            assert!((n[2] - n[0] - 2.0).abs() < 1e-9);
        }
        assert!(
            (d.template.objects[1].normalized()[3] - 0.3).abs() < 1e-9,
            "高さはそのまま"
        );
        d.match_size(false, true);
        assert!((d.template.objects[2].normalized()[3] - 1.0).abs() < 1e-9);
        let mut one = clean_doc(1);
        one.select_all();
        one.match_size(true, true);
        assert!(!one.dirty);
    }

    #[test]
    fn reorder_to_back_and_multi() {
        let mut d = doc_with(4);
        let ids: Vec<_> = d.template.objects.iter().map(|o| o.rect[0]).collect();
        d.selection = [1, 3].into();
        d.reorder(false);
        let order: Vec<_> = d.template.objects.iter().map(|o| o.rect[0]).collect();
        assert_eq!(order, vec![ids[1], ids[3], ids[0], ids[2]]);
        assert_eq!(d.selection, [0, 1].into());
        d.reorder(true);
        let order: Vec<_> = d.template.objects.iter().map(|o| o.rect[0]).collect();
        assert_eq!(order, vec![ids[0], ids[2], ids[1], ids[3]]);
        assert_eq!(d.selection, [2, 3].into());
        let mut none = clean_doc(2);
        none.reorder(true);
        assert!(!none.dirty);
    }

    #[test]
    fn set_layout_changes_header_once() {
        let mut d = doc_with(0);
        d.set_layout(1, 3, true);
        assert!(!d.dirty, "同じレイアウトなら何もしない");
        d.set_layout(2, 2, false);
        let h = &d.template.header;
        assert_eq!((h.cols, h.rows, h.is_portrait()), (2, 2, false));
        d.undo();
        assert_eq!(d.template.header.cols, 1);
    }

    #[test]
    fn selection_helpers() {
        let mut d = doc_with(2);
        d.template.objects.push(Object {
            tag_version: 3,
            kind: tpl::KIND_RECT,
            link: 0,
            rect: [0.0; 4],
            body: Body::Passthrough(vec![0; 81]),
            trailer: Some(0),
        });
        assert!(d.editable(0) && !d.editable(2) && !d.editable(99));
        d.select_all();
        assert_eq!(d.selection.len(), 3);
        assert_eq!(d.selected_editable(), vec![0, 1]);
        assert_eq!(d.bounds(&[]), None);
        let b = d.bounds(&[0, 1]).unwrap();
        assert_eq!(b[0], 0.0);
        assert_eq!(b[2], 1.5);
    }

    // ----- ファイル -----

    #[test]
    fn save_and_open_roundtrip() {
        let tmp = TempDir::new("doc-save");
        let path = tmp.path().join("下位").join("見本.TPL");
        let mut d = Document::new(starter_template(Header::default()), "新規", None);
        d.checkpoint(None);
        assert!(d.dirty);
        d.save_to(&path).expect("save");
        assert!(!d.dirty);
        assert_eq!(d.name, "見本");
        assert_eq!(d.path.as_deref(), Some(path.as_path()));
        let back = Document::open(&path).expect("open");
        assert_eq!(back.template, d.template);
        assert_eq!(back.name, "見本");
        assert_eq!(std::fs::read(&path).unwrap(), d.template.to_bytes());
    }

    #[test]
    fn open_reports_missing_and_broken_files() {
        let tmp = TempDir::new("doc-open");
        let missing = tmp.path().join("無い.TPL");
        let e = Document::open(&missing).err().expect("error");
        assert!(e.contains("読めません"), "{e}");
        let broken = tmp.path().join("壊れ.TPL");
        std::fs::write(&broken, b"not a template").unwrap();
        let e = Document::open(&broken).err().expect("error");
        assert!(e.contains("テンプレートとして読めません"), "{e}");
    }

    #[test]
    fn save_reports_unwritable_destination() {
        let tmp = TempDir::new("doc-save-err");
        let blocker = tmp.path().join("file");
        std::fs::write(&blocker, b"x").unwrap();
        let mut d = Document::new(Template::default(), "t", None);
        d.checkpoint(None);
        // ファイルの下にはフォルダを作れない
        let e = d.save_to(&blocker.join("x.TPL")).unwrap_err();
        assert!(e.contains("作れません"), "{e}");
        assert!(d.dirty, "失敗したら未保存のまま");
        assert!(d.path.is_none());
    }

    // ----- 置き場 -----

    #[test]
    fn library_scan_lists_only_layout_folders_sorted() {
        let tmp = TempDir::new("doc-lib");
        let root = tmp.path();
        let t = Template::default().to_bytes();
        for (dir, file) in [
            ("TEMP1x3_V", "b.TPL"),
            ("TEMP1x3_V", "a.tpl"),
            ("TEMP2x1_H", "z.TPL"),
            ("TEMP1x3_V", "memo.txt"),
            ("misc", "ignored.TPL"),
        ] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
            std::fs::write(root.join(dir).join(file), &t).unwrap();
        }
        std::fs::write(root.join("TEMP1x1_V"), b"file, not folder").unwrap();
        let lib = Library::scan(root).unwrap();
        let names: Vec<_> = lib
            .entries
            .iter()
            .map(|e| format!("{}/{}", e.folder, e.name))
            .collect();
        assert_eq!(names, vec!["TEMP1x3_V/a", "TEMP1x3_V/b", "TEMP2x1_H/z"]);
        assert!(!lib.is_export, "expinf が無い");
        std::fs::write(root.join("expinf"), EXPINF_TEXT).unwrap();
        assert!(Library::scan(root).unwrap().is_export);
        std::fs::write(root.join("expinf"), b"other").unwrap();
        assert!(!Library::scan(root).unwrap().is_export);
    }

    #[test]
    fn library_scan_fails_for_missing_root() {
        let tmp = TempDir::new("doc-lib-missing");
        let e = Library::scan(&tmp.path().join("無い")).unwrap_err();
        assert!(e.contains("開けません"), "{e}");
    }

    #[test]
    fn library_path_follows_layout() {
        let lib = Library {
            root: PathBuf::from("R"),
            ..Library::default()
        };
        let h = Header {
            cols: 2,
            rows: 1,
            orientation: 0,
            ..Header::default()
        };
        assert_eq!(
            lib.path_for(&h, "名前"),
            PathBuf::from("R/TEMP2x1_H/名前.TPL")
        );
    }

    // ----- 書き出し -----

    #[test]
    fn export_accepts_tmpexp_folder_and_validates_names() {
        let tmp = TempDir::new("doc-export");
        let t = Template::default();
        // TMPEXP を直接指定すると、その中に書く（二重にしない）
        let root = tmp.path().join("tmpexp");
        let written = export_templates(&root, &[("a".into(), t.clone())], false).unwrap();
        assert!(written[0].starts_with(&root));
        assert!(!root.join("TMPEXP").exists());
        // 不正な名前は書き出し前に弾く
        let e = export_templates(tmp.path(), &[("a/b".into(), t.clone())], false).unwrap_err();
        assert!(e.contains("使用できない文字"), "{e}");
        // 名前の前後の空白は取り除く
        let w = export_templates(tmp.path(), &[("  x  ".into(), t.clone())], false).unwrap();
        assert!(w[0].ends_with("x.TPL"));
        // 同名は overwrite が無ければ拒否、複数件は同じ expinf を共有
        let e = export_templates(tmp.path(), &[("x".into(), t.clone())], false).unwrap_err();
        assert!(e.contains("同名"), "{e}");
        let items = vec![("p".to_string(), t.clone()), ("q".to_string(), t)];
        assert_eq!(export_templates(tmp.path(), &items, true).unwrap().len(), 2);
        assert_eq!(
            std::fs::read(tmp.path().join("TMPEXP/expinf")).unwrap(),
            EXPINF_TEXT
        );
    }

    #[test]
    fn export_keeps_existing_expinf() {
        let tmp = TempDir::new("doc-export-inf");
        let root = tmp.path().join("TMPEXP");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("expinf"), b"keep").unwrap();
        export_templates(tmp.path(), &[("a".into(), Template::default())], false).unwrap();
        assert_eq!(std::fs::read(root.join("expinf")).unwrap(), b"keep");
    }

    // ----- 見本 -----

    #[test]
    fn starter_template_layouts() {
        let layouts = [(1u16, 3u16, 1u32), (2, 2, 0), (5, 5, 1), (1, 1, 0)];
        for (cols, rows, orientation) in layouts {
            let header = Header {
                cols,
                rows,
                orientation,
                ..Header::default()
            };
            let t = starter_template(header);
            assert_eq!(t.objects.len(), 1 + 5 * 2, "{cols}x{rows}");
            assert_eq!(t.objects[0].kind, tpl::KIND_PICTURE);
            assert!(t.objects[1..].iter().all(|o| o.kind == KIND_CAPTION));
            let frame = crate::layout::card_frame(&t);
            for o in &t.objects {
                let n = o.normalized();
                assert!(n[0] >= 0.0 && n[1] >= 0.0, "{cols}x{rows} {n:?}");
                assert!(n[2] <= frame.width + 1e-9 && n[3] <= frame.height + 1e-9);
            }
            assert_eq!(Template::parse(&t.to_bytes()).unwrap(), t);
        }
    }

    #[test]
    fn starter_arrangement_follows_the_card_shape() {
        // (横, 縦, 縦向き, 写真が左で表が右か)。実物の 1×3・1×4 縦は左右、他は上下
        let cases = [
            (1u16, 3u16, true, true),
            (1, 4, true, true),
            (1, 5, true, true),
            (1, 3, false, true),
            (1, 1, true, false),
            (1, 1, false, false),
            (1, 2, true, false),
            (2, 1, false, false),
            (2, 2, false, false),
            (2, 3, true, false),
            (3, 4, true, false),
            (4, 5, true, false),
            (5, 5, true, false),
            (10, 10, true, false),
        ];
        for (cols, rows, portrait, side_by_side) in cases {
            let header = Header {
                cols,
                rows,
                orientation: portrait as u32,
                ..Header::default()
            };
            let (w, h) = crate::layout::a4_division(&header);
            let t = starter_template(header);
            let name = format!("{cols}x{rows} portrait={portrait}");
            assert_eq!(t.objects.len(), 1 + 5 * 2, "{name}");
            // 物はすべて、A4 ÷ 分割数のカードの中に収まる（枠を広げて逃げていない）
            for o in &t.objects {
                let n = o.normalized();
                assert!(n[0] >= 0.0 && n[1] >= 0.0, "{name} {n:?}");
                assert!(n[2] <= w + 1e-9 && n[3] <= h + 1e-9, "{name} {n:?}");
            }
            let photo = t.objects[0].normalized();
            let table_left = t.objects[1..]
                .iter()
                .map(|o| o.normalized()[0])
                .fold(f64::MAX, f64::min);
            let table_top = t.objects[1..]
                .iter()
                .map(|o| o.normalized()[1])
                .fold(f64::MAX, f64::min);
            if side_by_side {
                assert!(photo[2] <= table_left, "{name}: 写真が表の左に無い");
            } else {
                assert!(photo[3] <= table_top, "{name}: 写真が表の上に無い");
                assert!(photo[3] - photo[1] > 0.0, "{name}");
            }
        }
    }

    #[test]
    fn starter_fits_inside_the_card_for_every_free_division() {
        // 「任意」で選べる全分割（1〜10 × 1〜10）と両方の向きで、写真の高さ・幅が正になり、
        // 物がすべて A4 ÷ 分割数のカードの中に収まる（枠を広げて逃げない）
        for cols in 1..=10u16 {
            for rows in 1..=10u16 {
                for portrait in [true, false] {
                    let header = Header {
                        cols,
                        rows,
                        orientation: portrait as u32,
                        ..Header::default()
                    };
                    let (w, h) = crate::layout::a4_division(&header);
                    let t = starter_template(header);
                    let name = format!("{cols}x{rows} portrait={portrait}");
                    let photo = t.objects[0].normalized();
                    assert!(
                        photo[2] - photo[0] > 0.0 && photo[3] - photo[1] > 0.0,
                        "{name}: 写真枠が反転・つぶれている {photo:?}"
                    );
                    for o in &t.objects {
                        let n = o.normalized();
                        assert!(
                            n[0] >= -1e-9 && n[1] >= -1e-9 && n[2] <= w + 1e-9 && n[3] <= h + 1e-9,
                            "{name}: カードの外にはみ出す {n:?}（カード {w:.3} × {h:.3}）"
                        );
                    }
                    // 写真と表は重ならない
                    let table = t.objects[1..].iter().map(|o| o.normalized());
                    for r in table {
                        let overlap_x = photo[0] < r[2] - 1e-9 && r[0] < photo[2] - 1e-9;
                        let overlap_y = photo[1] < r[3] - 1e-9 && r[1] < photo[3] - 1e-9;
                        assert!(!(overlap_x && overlap_y), "{name}: 写真と表が重なる");
                    }
                }
            }
        }
    }

    #[test]
    fn known_fields_are_unique() {
        let set: BTreeSet<_> = KNOWN_FIELDS.iter().collect();
        assert_eq!(set.len(), KNOWN_FIELDS.len());
    }

    #[test]
    fn construction_fields_are_unique_and_disjoint_from_known() {
        let set: BTreeSet<_> = CONSTRUCTION_FIELDS.iter().collect();
        assert_eq!(set.len(), CONSTRUCTION_FIELDS.len());
        for f in CONSTRUCTION_FIELDS {
            assert!(
                !KNOWN_FIELDS.contains(f),
                "写真情報と工事情報で項目名が重複: {f}"
            );
            assert!(is_construction_field(f));
        }
        assert!(!is_construction_field("写真タイトル"));
        assert!(label_text_follows_field("工事名称", ""));
        assert!(!label_text_follows_field("自由見出し", ""));
    }

    #[test]
    fn construction_field_sets_t108_minus_one_and_preserves_other_roles() {
        let mut doc = Document::new(Template::default(), "test", None);
        let i = doc.add_caption("", "工事名称", true, [0.1, 0.1, 2.0, 0.4]);
        let Body::Caption(c) = &doc.template.objects[i].body else {
            unreachable!();
        };
        assert_eq!(c.t108, -1);

        let (li, vi) = doc.add_field_row("受注者名", (0.1, 0.5), 1.0, 2.0, 0.3);
        for idx in [li, vi] {
            let Body::Caption(c) = &doc.template.objects[idx].body else {
                unreachable!();
            };
            assert_eq!(c.t108, -1);
        }

        // 工事情報の後に写真情報を追加しても、t108 は 0 に戻る
        let pi = doc.add_caption("", "写真タイトル", true, [0.1, 1.0, 2.0, 1.3]);
        let Body::Caption(pc) = &doc.template.objects[pi].body else {
            unreachable!();
        };
        assert_eq!(pc.t108, 0);

        // sync_t108_for_field は固定文字 (is_value=-1) と是正後 (t108=1) を壊さない
        let mut fixed = CaptionBody::new("固定", "", false, 12);
        fixed.is_value = -1;
        fixed.t108 = -1;
        fixed.sync_t108_for_field(false);
        assert_eq!(fixed.t108, -1);

        let mut after = CaptionBody::new("工種", "工種", false, 12);
        after.t108 = 1;
        after.sync_t108_for_field(false);
        assert_eq!(after.t108, 1);
        after.sync_t108_for_field(true);
        assert_eq!(after.t108, -1);
    }

    #[test]
    fn bulk_label_rename_groups_skips_non_labels_handles_mixed_and_undoes_once() {
        let mut doc = Document::new(Template::default(), "bulk", None);
        // 項目名セル（同じ field が 2 つ、異なる text で混在）
        let l1 = doc.add_caption("工種", "工種", false, [0.1, 0.1, 1.0, 0.4]);
        let l2 = doc.add_caption("工　種", "工種", false, [0.1, 0.5, 1.0, 0.8]);
        // 項目値セル（対象外）
        let v1 = doc.add_caption("", "工種", true, [1.0, 0.1, 2.0, 0.4]);
        // 揃っている別項目
        let l3 = doc.add_caption("撮影日", "撮影年月日", false, [0.1, 0.9, 1.0, 1.2]);
        // 固定文字 (is_value=-1) と自由文字 (field="") は対象外
        let fixed_idx = doc.add_caption("固定見出し", "", false, [0.1, 1.3, 1.0, 1.6]);
        if let Body::Caption(c) = &mut doc.template.objects[fixed_idx].body {
            c.is_value = -1;
            c.field = SjisString::from_str("工種");
        }
        let free_idx = doc.add_caption("メモ", "", false, [0.1, 1.7, 1.0, 2.0]);

        let mut rows = doc.bulk_label_rows();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].field, "工種");
        assert_eq!(rows[0].count, 2);
        assert_eq!(rows[0].initial, None);
        assert_eq!(rows[0].text, "");
        assert_eq!(rows[1].field, "撮影年月日");
        assert_eq!(rows[1].count, 1);
        assert_eq!(rows[1].initial.as_deref(), Some("撮影日"));

        // 未編集のまま適用しても何も変わらない（Undo 履歴も増えない）
        let undo_before = doc.can_undo();
        assert_eq!(doc.apply_bulk_label_rename(&rows), 0);
        assert_eq!(doc.can_undo(), undo_before);

        // 混在している「工種」を「工種名」へ、「撮影年月日」を既定値へ一括変更
        rows[0].text = "工種名".into();
        rows[0].edited = true;
        rows[1].text = "撮影年月日".into();
        rows[1].edited = true;
        assert_eq!(doc.apply_bulk_label_rename(&rows), 3);

        let text_of = |d: &Document, idx: usize| match &d.template.objects[idx].body {
            Body::Caption(c) => c.text.to_string_lossy(),
            _ => unreachable!(),
        };
        assert_eq!(text_of(&doc, l1), "工種名");
        assert_eq!(text_of(&doc, l2), "工種名");
        assert_eq!(text_of(&doc, l3), "撮影年月日");
        // 対象外は不変
        assert_eq!(text_of(&doc, v1), "");
        assert_eq!(text_of(&doc, fixed_idx), "固定見出し");
        assert_eq!(text_of(&doc, free_idx), "メモ");

        // Undo 1 回ですべて元に戻る
        doc.undo();
        assert_eq!(text_of(&doc, l1), "工種");
        assert_eq!(text_of(&doc, l2), "工　種");
        assert_eq!(text_of(&doc, l3), "撮影日");
    }
}

//! 編集面での操作（押す・動かす・離す・クリック）の判断。
//!
//! egui に依存しない。座標はインチ、修飾キーは自前の `Mods` で受け取り、
//! 画面座標からの換算や px の許容幅の換算は呼び出し側（`show`）が行う。
//! 文書（`Document`）を書き換えるが、描画や入力の読み取りはしない。

use super::geometry::{Handle, bounds_of, norm};
use super::snap::{best_snap, candidates, snap, snap_point};
use super::state::Drag;
use super::tool::{TableSpec, Tool, default_size, place};
use crate::doc::{ClickMods, Document, TableRegion};
use crate::layout::CardFrame;
use crate::tpl::{Body, MM_PER_INCH};

/// インチ座標の点
pub(super) type Pt = (f64, f64);

#[derive(Clone, Copy, Default)]
pub(super) struct Mods {
    pub(super) shift: bool,
    pub(super) alt: bool,
    /// Ctrl（Mac は Cmd）
    pub(super) toggle: bool,
}

impl Mods {
    /// 選択を作り直さず、いまの選択に加える操作か（Shift か Ctrl）
    fn extends_selection(self) -> bool {
        self.shift || self.toggle
    }
}

/// 吸着の設定。`tol` は吸着が効く距離（インチ）
pub(super) struct SnapCfg {
    pub(super) grid: f64,
    pub(super) grid_on: bool,
    pub(super) objects_on: bool,
    pub(super) tol: f64,
}

/// 判断に必要な周辺の条件。許容幅は px をインチに換算した値
pub(super) struct Env<'a> {
    pub(super) frame: &'a CardFrame,
    pub(super) mods: Mods,
    pub(super) snap: SnapCfg,
    pub(super) hit_tol: f64,
    pub(super) handle_tol: f64,
    pub(super) table: &'a TableSpec,
}

/// 表組の列境界（項目名と項目値の境）のヒット情報
#[derive(Clone, Debug, PartialEq)]
pub(super) struct ColumnDividerHit {
    pub(super) x: f64,
    pub(super) min_y: f64,
    pub(super) max_y: f64,
    pub(super) min_x: f64,
    pub(super) max_x: f64,
    pub(super) pairs: Vec<(usize, usize)>,
}

/// 押した場所にあるもの
#[derive(Debug, PartialEq)]
pub(super) enum Target {
    Handle(usize, Handle),
    MultiHandle(Handle),
    ColumnDivider(ColumnDividerHit),
    Object(usize),
    Empty,
}

/// 押したときの結果。`drag` が無ければドラッグは始まらない
pub(super) struct Press {
    pub(super) drag: Option<Drag>,
    pub(super) status: Option<String>,
}

/// ドラッグ中の 1 フレームの結果
#[derive(Default)]
pub(super) struct Fx {
    pub(super) guides_x: Vec<f64>,
    pub(super) guides_y: Vec<f64>,
    pub(super) status: Option<String>,
    /// 画面を動かす量（px）。`Pan` のときだけ
    pub(super) pan: Option<(f32, f32)>,
}

// ----- 押した場所の判定 -----

fn single_selected(doc: &Document) -> Option<usize> {
    match doc.selected_editable().as_slice() {
        [i] => Some(*i),
        _ => None,
    }
}

/// 2 つ以上の編集可能部品を選んでいるときの、部品番号と外接ボックス
pub(super) fn multi_selected_bounds(doc: &Document) -> Option<(Vec<usize>, [f64; 4])> {
    let sel = doc.selected_editable();
    if sel.len() < 2 {
        return None;
    }
    let bounds = bounds_of(sel.iter().map(|&i| doc.template.objects[i].normalized()));
    Some((sel, bounds))
}

/// 点にある物（重なっていれば前面）
pub(super) fn hit_object(doc: &Document, p: Pt, tol: f64) -> Option<usize> {
    doc.template
        .objects
        .iter()
        .enumerate()
        .rev()
        .find_map(|(i, o)| {
            let n = o.normalized();
            (p.0 >= n[0] - tol && p.0 <= n[2] + tol && p.1 >= n[1] - tol && p.1 <= n[3] + tol)
                .then_some(i)
        })
}

/// 1 つ、または複数選んでいるときの大きさ変更ハンドル
fn handle_under(doc: &Document, p: Pt, tol: f64) -> Option<Target> {
    if let Some(i) = single_selected(doc) {
        let r = doc.template.objects[i].normalized();
        return Handle::ALL
            .into_iter()
            .find(|h| {
                let (hx, hy) = h.at(r);
                (p.0 - hx).abs() <= tol && (p.1 - hy).abs() <= tol
            })
            .map(|h| Target::Handle(i, h));
    }
    if let Some((_, r)) = multi_selected_bounds(doc) {
        return Handle::ALL
            .into_iter()
            .find(|h| {
                let (hx, hy) = h.at(r);
                (p.0 - hx).abs() <= tol && (p.1 - hy).abs() <= tol
            })
            .map(Target::MultiHandle);
    }
    None
}

/// 表組（左右に接する「項目名＋項目値」ペア）の列境界にポインタがあるか調べる
fn column_divider_under(doc: &Document, p: Pt, tol: f64) -> Option<ColumnDividerHit> {
    let sel = doc.selected_editable();
    let multi_mode = sel.len() >= 2;
    let pool: Vec<(usize, [f64; 4], bool, &[u8])> = if multi_mode {
        sel.into_iter()
            .filter_map(|i| match &doc.template.objects[i].body {
                Body::Caption(c) => Some((
                    i,
                    doc.template.objects[i].normalized(),
                    c.is_value_cell(),
                    c.field.0.as_slice(),
                )),
                _ => None,
            })
            .collect()
    } else {
        doc.template
            .objects
            .iter()
            .enumerate()
            .filter_map(|(i, o)| match &o.body {
                Body::Caption(c) => {
                    Some((i, o.normalized(), c.is_value_cell(), c.field.0.as_slice()))
                }
                _ => None,
            })
            .collect()
    };
    if pool.len() < 2 {
        return None;
    }

    // 同じ行で左右に接し、同じ非空項目を持つ「項目名（左）＋項目値（右）」のペア（隙間 1 mm 以下）を列挙
    let gap_tol = 1.0 / MM_PER_INCH;
    let mut all_pairs: Vec<(usize, usize, f64, f64, f64)> = Vec::new();
    for &(li, lr, l_is_val, l_field) in &pool {
        if l_is_val || l_field.is_empty() {
            continue;
        }
        let lc = (lr[1] + lr[3]) / 2.0;
        let mut best: Option<(usize, f64, f64, f64, f64)> = None;
        for &(ri, rr, r_is_val, r_field) in &pool {
            if ri == li || !r_is_val || r_field != l_field {
                continue;
            }
            let rc = (rr[1] + rr[3]) / 2.0;
            if rc < lr[1] || rc > lr[3] || lc < rr[1] || lc > rr[3] {
                continue;
            }
            let gap = (rr[0] - lr[2]).abs();
            if rr[0] >= lr[0] && gap <= gap_tol {
                let x = (lr[2] + rr[0]) / 2.0;
                let y0 = lr[1].min(rr[1]);
                let y1 = lr[3].max(rr[3]);
                if best.is_none_or(|b| gap < b.4) {
                    best = Some((ri, x, y0, y1, gap));
                }
            }
        }
        if let Some((ri, x, y0, y1, _)) = best {
            all_pairs.push((li, ri, x, y0, y1));
        }
    }

    // ポインタが載っている境界ペアを見つける
    let seed = *all_pairs
        .iter()
        .filter(|&&(_, _, x, y0, y1)| (p.0 - x).abs() <= tol && p.1 >= y0 && p.1 <= y1)
        .min_by(|a, b| (p.0 - a.2).abs().total_cmp(&(p.0 - b.2).abs()))?;

    let x_tol = 0.5 / MM_PER_INCH;
    let seed_x = seed.2;
    let mut aligned: Vec<(usize, usize, f64, f64, f64)> = all_pairs
        .into_iter()
        .filter(|&(_, _, x, _, _)| (x - seed_x).abs() <= x_tol)
        .collect();
    aligned.sort_by(|a, b| a.3.total_cmp(&b.3));

    // 非複数選択時は、ポインタのある行から上下に接する連続行（行間 2 mm 以下）だけを対象にする
    let group: Vec<(usize, usize, f64, f64, f64)> = if multi_mode {
        aligned
    } else {
        let seed_idx = aligned
            .iter()
            .position(|&(l, r, _, _, _)| l == seed.0 && r == seed.1)?;
        let row_gap = 2.0 / MM_PER_INCH;
        let mut start = seed_idx;
        while start > 0 && aligned[start].3 - aligned[start - 1].4 <= row_gap {
            start -= 1;
        }
        let mut end = seed_idx;
        while end + 1 < aligned.len() && aligned[end + 1].3 - aligned[end].4 <= row_gap {
            end += 1;
        }
        aligned[start..=end].to_vec()
    };

    let min_cell = 3.0 / MM_PER_INCH;
    let mut min_x = f64::NEG_INFINITY;
    let mut max_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    let mut pairs = Vec::with_capacity(group.len());
    for (l, r, _, y0, y1) in group {
        let lr = doc.template.objects[l].normalized();
        let rr = doc.template.objects[r].normalized();
        min_x = min_x.max(lr[0] + min_cell);
        max_x = max_x.min(rr[2] - min_cell);
        min_y = min_y.min(y0);
        max_y = max_y.max(y1);
        pairs.push((l, r));
    }
    if min_x >= max_x {
        return None;
    }
    Some(ColumnDividerHit {
        x: seed_x,
        min_y,
        max_y,
        min_x,
        max_x,
        pairs,
    })
}

/// 押した場所にあるものを調べる（ハンドル → 列境界 → 物 の順で優先）
pub(super) fn locate(doc: &Document, p: Pt, env: &Env) -> Target {
    if let Some(t) = handle_under(doc, p, env.handle_tol) {
        t
    } else if let Some(hit) = column_divider_under(doc, p, env.handle_tol) {
        Target::ColumnDivider(hit)
    } else if let Some(i) = hit_object(doc, p, env.hit_tol) {
        Target::Object(i)
    } else {
        Target::Empty
    }
}

/// 配置の終点（方眼に吸着する設定なら寄せる）
pub(super) fn place_point(p: Pt, env: &Env) -> Pt {
    snap_point(p, env.snap.grid, env.snap.grid_on)
}

// ----- 押す -----

/// 左ボタンを押してドラッグが始まったときの遷移。`p0` は押した位置
pub(super) fn press(doc: &mut Document, tool: Tool, p0: Pt, env: &Env) -> Press {
    let mut out = Press {
        drag: None,
        status: None,
    };
    if tool != Tool::Select {
        out.drag = Some(Drag::Place {
            tool,
            start: place_point(p0, env),
        });
        return out;
    }
    match locate(doc, p0, env) {
        Target::Handle(idx, handle) => {
            doc.checkpoint(None);
            out.drag = Some(Drag::Resize {
                idx,
                handle,
                orig: doc.template.objects[idx].normalized(),
            });
        }
        Target::MultiHandle(handle) => {
            if let Some((ids, orig_bounds)) = multi_selected_bounds(doc) {
                doc.checkpoint(None);
                let origin = ids
                    .into_iter()
                    .map(|i| (i, doc.template.objects[i].normalized()))
                    .collect();
                out.drag = Some(Drag::MultiResize {
                    handle,
                    orig_bounds,
                    origin,
                });
            }
        }
        Target::ColumnDivider(hit) => {
            doc.checkpoint(None);
            out.drag = Some(Drag::ColumnDivider {
                pairs: hit.pairs,
                orig_x: hit.x,
                min_x: hit.min_x,
                max_x: hit.max_x,
                min_y: hit.min_y,
                max_y: hit.max_y,
            });
        }
        Target::Object(i) => {
            if !doc.selection.contains(&i) {
                if !env.mods.extends_selection() {
                    doc.selection.clear();
                }
                doc.selection.insert(i);
                doc.set_anchor(i);
            }
            let origin: Vec<(usize, [f64; 4])> = doc
                .selected_editable()
                .into_iter()
                .map(|k| (k, doc.template.objects[k].rect))
                .collect();
            if origin.is_empty() {
                out.status = Some(
                    "この部品は本体の形式のまま保持しています（移動・変更はできません）".into(),
                );
            } else {
                doc.checkpoint(None);
                let origin = if env.mods.alt {
                    // Alt を押しながらドラッグで複製
                    let copies: Vec<_> = origin
                        .iter()
                        .map(|(k, _)| doc.template.objects[*k].clone())
                        .collect();
                    let start = doc.template.objects.len();
                    doc.template.objects.extend(copies);
                    doc.selection = (start..doc.template.objects.len()).collect();
                    doc.selection
                        .iter()
                        .map(|&k| (k, doc.template.objects[k].rect))
                        .collect()
                } else {
                    origin
                };
                out.drag = Some(Drag::Move { start: p0, origin });
            }
        }
        Target::Empty => {
            if !env.mods.extends_selection() {
                doc.selection.clear();
            }
            out.drag = Some(Drag::Marquee { start: p0 });
        }
    }
    out
}

// ----- 動かす -----

/// ドラッグ中の 1 フレーム。`px` は画面の位置、`p` はインチの位置
pub(super) fn drag(doc: &mut Document, d: &mut Drag, px: (f32, f32), p: Pt, env: &Env) -> Fx {
    let mut fx = Fx::default();
    match d {
        Drag::Pan { last } => {
            fx.pan = Some((px.0 - last.0, px.1 - last.1));
            *last = px;
        }
        Drag::Move { start, origin } => {
            let (mut dx, mut dy) = (p.0 - start.0, p.1 - start.1);
            if env.mods.shift {
                // Shift で縦横どちらかに固定
                if dx.abs() > dy.abs() {
                    dy = 0.0;
                } else {
                    dx = 0.0;
                }
            }
            let moving: Vec<usize> = origin.iter().map(|(k, _)| *k).collect();
            let b = bounds_of(origin.iter().map(|(_, r)| norm(*r)));
            let moved_b = [b[0] + dx, b[1] + dy, b[2] + dx, b[3] + dy];
            let (cx, cy) = candidates(doc, env.frame, &moving, env.snap.objects_on);
            let (sx, gx) = best_snap(
                &[moved_b[0], (moved_b[0] + moved_b[2]) / 2.0, moved_b[2]],
                &cx,
                env.snap.tol,
            );
            let (sy, gy) = best_snap(
                &[moved_b[1], (moved_b[1] + moved_b[3]) / 2.0, moved_b[3]],
                &cy,
                env.snap.tol,
            );
            if let Some(g) = gx {
                dx += sx;
                fx.guides_x.push(g);
            } else if env.snap.grid_on {
                dx += snap(moved_b[0], env.snap.grid) - moved_b[0];
            }
            if let Some(g) = gy {
                dy += sy;
                fx.guides_y.push(g);
            } else if env.snap.grid_on {
                dy += snap(moved_b[1], env.snap.grid) - moved_b[1];
            }
            for (k, r) in origin.iter() {
                doc.template.objects[*k].set_rect([r[0] + dx, r[1] + dy, r[2] + dx, r[3] + dy]);
            }
            fx.status = Some(format!(
                "移動 {:+.1} mm, {:+.1} mm",
                dx * MM_PER_INCH,
                dy * MM_PER_INCH
            ));
        }
        Drag::Resize { idx, handle, orig } => {
            let (mut x, mut y) = p;
            let (ml, mt, mr, mb) = handle.moves();
            let (cx, cy) = candidates(doc, env.frame, &[*idx], env.snap.objects_on);
            let (sx, gx) = best_snap(&[x], &cx, env.snap.tol);
            let (sy, gy) = best_snap(&[y], &cy, env.snap.tol);
            if let Some(g) = gx {
                x += sx;
                fx.guides_x.push(g);
            } else if env.snap.grid_on {
                x = snap(x, env.snap.grid);
            }
            if let Some(g) = gy {
                y += sy;
                fx.guides_y.push(g);
            } else if env.snap.grid_on {
                y = snap(y, env.snap.grid);
            }
            let min = 1.0 / MM_PER_INCH;
            let mut r = *orig;
            if ml {
                r[0] = x.min(r[2] - min);
            }
            if mr {
                r[2] = x.max(r[0] + min);
            }
            if mt {
                r[1] = y.min(r[3] - min);
            }
            if mb {
                r[3] = y.max(r[1] + min);
            }
            doc.template.objects[*idx].set_rect(r);
            fx.status = Some(format!(
                "幅 {:.1} mm × 高さ {:.1} mm",
                (r[2] - r[0]) * MM_PER_INCH,
                (r[3] - r[1]) * MM_PER_INCH
            ));
        }
        Drag::MultiResize {
            handle,
            orig_bounds,
            origin,
        } => {
            let (mut x, mut y) = p;
            let (ml, mt, mr, mb) = handle.moves();
            let ids: Vec<usize> = origin.iter().map(|(i, _)| *i).collect();
            let (cx, cy) = candidates(doc, env.frame, &ids, env.snap.objects_on);
            let (sx, gx) = best_snap(&[x], &cx, env.snap.tol);
            let (sy, gy) = best_snap(&[y], &cy, env.snap.tol);
            if let Some(g) = gx {
                x += sx;
                fx.guides_x.push(g);
            } else if env.snap.grid_on {
                x = snap(x, env.snap.grid);
            }
            if let Some(g) = gy {
                y += sy;
                fx.guides_y.push(g);
            } else if env.snap.grid_on {
                y = snap(y, env.snap.grid);
            }
            let min = 1.0 / MM_PER_INCH;
            let mut nb = *orig_bounds;
            if ml {
                nb[0] = x.min(nb[2] - min);
            }
            if mr {
                nb[2] = x.max(nb[0] + min);
            }
            if mt {
                nb[1] = y.min(nb[3] - min);
            }
            if mb {
                nb[3] = y.max(nb[1] + min);
            }
            let ow = orig_bounds[2] - orig_bounds[0];
            let oh = orig_bounds[3] - orig_bounds[1];
            let scale_x = if ow > 1e-9 { (nb[2] - nb[0]) / ow } else { 1.0 };
            let scale_y = if oh > 1e-9 { (nb[3] - nb[1]) / oh } else { 1.0 };
            for &(k, r) in origin.iter() {
                if let Some(obj) = doc.template.objects.get_mut(k) {
                    let l = nb[0] + (r[0] - orig_bounds[0]) * scale_x;
                    let t = nb[1] + (r[1] - orig_bounds[1]) * scale_y;
                    let rr = nb[0] + (r[2] - orig_bounds[0]) * scale_x;
                    let b = nb[1] + (r[3] - orig_bounds[1]) * scale_y;
                    obj.set_rect([l, t, rr, b]);
                }
            }
            fx.status = Some(format!(
                "幅 {:.1} mm × 高さ {:.1} mm",
                (nb[2] - nb[0]) * MM_PER_INCH,
                (nb[3] - nb[1]) * MM_PER_INCH
            ));
        }
        Drag::ColumnDivider {
            pairs,
            orig_x,
            min_x,
            max_x,
            ..
        } => {
            let mut x = p.0;
            let ids: Vec<usize> = pairs.iter().flat_map(|&(l, r)| [l, r]).collect();
            let (cx, _) = candidates(doc, env.frame, &ids, env.snap.objects_on);
            let (sx, gx) = best_snap(&[x], &cx, env.snap.tol);
            if let Some(g) = gx {
                x += sx;
                fx.guides_x.push(g);
            } else if env.snap.grid_on {
                x = snap(x, env.snap.grid);
            }
            let x = x.clamp(*min_x, *max_x);
            for &(l, r) in pairs.iter() {
                if l >= doc.template.objects.len() || r >= doc.template.objects.len() {
                    continue;
                }
                let mut lr = doc.template.objects[l].normalized();
                let mut rr = doc.template.objects[r].normalized();
                lr[2] = x;
                rr[0] = x;
                doc.template.objects[l].rect = lr;
                doc.template.objects[r].rect = rr;
            }
            fx.status = Some(format!("列の区切り {:+.1} mm", (x - *orig_x) * MM_PER_INCH));
        }
        // 範囲選択と配置の途中は、文書を変えない（枠の表示は呼び出し側）
        Drag::Marquee { .. } | Drag::Place { .. } => {}
    }
    fx
}

// ----- 離す -----

/// 部品ごとの、向きをそろえた矩形（番号は部品の番号）
fn normalized_rects(doc: &Document) -> Vec<[f64; 4]> {
    doc.template
        .objects
        .iter()
        .map(|o| o.normalized())
        .collect()
}

/// `area` の中に、すっかり含まれる部品の番号
fn parts_inside(rects: &[[f64; 4]], area: [f64; 4]) -> Vec<usize> {
    rects
        .iter()
        .enumerate()
        .filter(|(_, n)| n[0] >= area[0] && n[2] <= area[2] && n[1] >= area[1] && n[3] <= area[3])
        .map(|(i, _)| i)
        .collect()
}

/// ドラッグを終えたときの遷移。`p` は離した位置（読み取れなければ `None`）
pub(super) fn release(doc: &mut Document, d: Drag, p: Option<Pt>, tool: &mut Tool, env: &Env) {
    match d {
        Drag::Marquee { start } => {
            if let Some(p) = p {
                let (a, b) = (
                    (start.0.min(p.0), start.1.min(p.1)),
                    (start.0.max(p.0), start.1.max(p.1)),
                );
                let rects = normalized_rects(doc);
                doc.selection
                    .extend(parts_inside(&rects, [a.0, a.1, b.0, b.1]));
            }
        }
        Drag::Place { tool: t, start } => {
            if let Some(p) = p {
                place(doc, t, start, place_point(p, env), env.table);
                *tool = Tool::Select;
            }
        }
        Drag::Move { .. }
        | Drag::Resize { .. }
        | Drag::MultiResize { .. }
        | Drag::ColumnDivider { .. }
        | Drag::Pan { .. } => doc.end_coalesce(),
    }
}

// ----- クリック -----

/// 左クリック。ツールを選んでいれば既定の大きさで置き、そうでなければ選択を切り替える
pub(super) fn click(doc: &mut Document, tool: &mut Tool, p: Pt, env: &Env) {
    if *tool != Tool::Select {
        let s = place_point(p, env);
        let (w, h) = default_size(*tool, env.table);
        place(doc, *tool, s, (s.0 + w, s.1 + h), env.table);
        *tool = Tool::Select;
    } else if let Some(i) = hit_object(doc, p, env.hit_tol) {
        let mods = ClickMods {
            shift: env.mods.shift,
            toggle: env.mods.toggle,
        };
        // Shift+クリックは、起点の部品と押した部品を含む矩形に、すっかり含まれる部品を選ぶ（矩形選択と同じ規則）
        let rects = normalized_rects(doc);
        doc.click_select_by(&[i], mods, |anchor| {
            let span = bounds_of([*rects.get(anchor)?, *rects.get(i)?].into_iter());
            Some(parts_inside(&rects, span))
        });
    } else if !env.mods.extends_selection() {
        doc.selection.clear();
    }
}

/// ダブルクリック。文字項目の上なら選んで、文字欄を編集する合図（`true`）を返す
/// ダブルクリックの結果
#[derive(Debug, PartialEq)]
pub(super) enum DoubleClickResult {
    None,
    FocusProps,
    EditTable(TableRegion),
}

/// ダブルクリック。
/// - 2 行以上連続する表組の一部なら表組全体を選択して「表組の編集」を要求
/// - 単一の文字項目ならその部品を選択してプロパティ欄のテキスト入力へフォーカス
/// - 施工管理値ならその部品を選択してプロパティ欄の施工管理値設定へフォーカス
pub(super) fn double_click(doc: &mut Document, p: Pt, env: &Env) -> DoubleClickResult {
    match hit_object(doc, p, env.hit_tol) {
        Some(i) if matches!(doc.template.objects[i].body, Body::Caption(_)) => {
            if let Some(region) = doc.table_region_at(i) {
                doc.selection = region.rows.iter().flat_map(|&(l, r)| [l, r]).collect();
                DoubleClickResult::EditTable(region)
            } else {
                doc.selection = [i].into();
                DoubleClickResult::FocusProps
            }
        }
        Some(i) if matches!(doc.template.objects[i].body, Body::CmValue(_)) => {
            doc.selection = [i].into();
            DoubleClickResult::FocusProps
        }
        _ => DoubleClickResult::None,
    }
}

/// 右クリック。選んでいない物の上なら、その物だけを選ぶ
pub(super) fn secondary_click(doc: &mut Document, p: Pt, env: &Env) {
    if let Some(i) = hit_object(doc, p, env.hit_tol)
        && !doc.selection.contains(&i)
    {
        doc.selection = [i].into();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::card_frame;
    use crate::tpl::{CaptionBody, Object, PictureBody, Template};

    const NO_MODS: Mods = Mods {
        shift: false,
        alt: false,
        toggle: false,
    };
    const SHIFT: Mods = Mods {
        shift: true,
        alt: false,
        toggle: false,
    };
    const CTRL: Mods = Mods {
        shift: false,
        alt: false,
        toggle: true,
    };
    const CTRL_SHIFT: Mods = Mods {
        shift: true,
        alt: false,
        toggle: true,
    };
    const ALT: Mods = Mods {
        shift: false,
        alt: true,
        toggle: false,
    };

    fn cap(rect: [f64; 4]) -> Object {
        Object::new(Body::Caption(CaptionBody::new("a", "", false, 12)), rect)
    }

    fn pic(rect: [f64; 4]) -> Object {
        Object::new(Body::Picture(PictureBody::default()), rect)
    }

    fn locked(rect: [f64; 4]) -> Object {
        Object {
            tag_version: 1,
            kind: crate::tpl::KIND_DRAW_OBJECT,
            link: 0,
            rect,
            body: Body::Passthrough(vec![0; 22]),
            trailer: None,
        }
    }

    /// 履歴も選択も未保存の印も無い文書
    fn doc_of(objects: Vec<Object>) -> Document {
        Document::new(
            Template {
                objects,
                ..Template::default()
            },
            "t",
            None,
        )
    }

    /// 100 ppi 相当の許容幅（hit 0.03in, ハンドル 0.065in, 吸着 0.07in）。吸着は切ってある
    fn env_with(frame: &CardFrame, mods: Mods) -> Env<'_> {
        Env {
            frame,
            mods,
            snap: SnapCfg {
                grid: 0.1,
                grid_on: false,
                objects_on: false,
                tol: 0.07,
            },
            hit_tol: 0.03,
            handle_tol: 0.065,
            table: Box::leak(Box::new(TableSpec::default())),
        }
    }

    fn two_and_picture() -> Vec<Object> {
        vec![
            cap([1.0, 1.0, 2.0, 1.5]),
            cap([3.0, 1.0, 4.0, 1.5]),
            pic([5.0, 1.0, 6.0, 2.0]),
        ]
    }

    /// (押す前の選択, 修飾キー, 押した後の選択, 動かす物)
    type PressCase<'a> = (&'a [usize], Mods, &'a [usize], &'a [usize]);
    /// (押す前の選択, 位置, 修飾キー, 押した後の選択)
    type ClickCase<'a> = (&'a [usize], Pt, Mods, &'a [usize]);

    fn move_drag(origin: &[(usize, [f64; 4])], start: Pt) -> Drag {
        Drag::Move {
            start,
            origin: origin.to_vec(),
        }
    }

    fn assert_rect(actual: [f64; 4], expected: [f64; 4]) {
        for k in 0..4 {
            assert!(
                (actual[k] - expected[k]).abs() < 1e-9,
                "{actual:?} != {expected:?}"
            );
        }
    }

    // ----- 押した場所の判定 -----

    #[test]
    fn hit_object_prefers_front_and_uses_tolerance() {
        let doc = doc_of(vec![cap([1.0, 1.0, 3.0, 3.0]), cap([2.0, 2.0, 4.0, 4.0])]);
        // (点, 許容幅, 期待)
        let cases = [
            ((2.5, 2.5), 0.0, Some(1)),
            ((1.5, 1.5), 0.0, Some(0)),
            ((0.5, 0.5), 0.0, None),
            ((0.98, 1.5), 0.03, Some(0)),
            ((0.96, 1.5), 0.03, None),
            ((4.03, 4.0), 0.03, Some(1)),
        ];
        for (p, tol, expected) in cases {
            assert_eq!(hit_object(&doc, p, tol), expected, "{p:?} {tol}");
        }
    }

    #[test]
    fn hit_object_normalizes_reversed_rects() {
        let doc = doc_of(vec![cap([3.0, 3.0, 1.0, 1.0])]);
        assert_eq!(hit_object(&doc, (2.0, 2.0), 0.0), Some(0));
    }

    #[test]
    fn locate_prefers_handle_of_the_single_selected_object() {
        let frame = card_frame(&Template::default());
        let env = env_with(&frame, NO_MODS);
        let mut doc = doc_of(two_and_picture());
        // 何も選んでいなければハンドルは無く、物だけ
        assert_eq!(locate(&doc, (2.0, 1.5), &env), Target::Object(0));
        assert_eq!(locate(&doc, (2.5, 3.0), &env), Target::Empty);
        doc.selection = [0].into();
        assert_eq!(
            locate(&doc, (2.0, 1.5), &env),
            Target::Handle(0, Handle::SE)
        );
        assert_eq!(
            locate(&doc, (1.0, 1.25), &env),
            Target::Handle(0, Handle::W)
        );
        // 選択物の外にはみ出したハンドルの領域も拾う
        assert_eq!(
            locate(&doc, (2.06, 1.5), &env),
            Target::Handle(0, Handle::SE)
        );
        assert_eq!(locate(&doc, (2.08, 1.5), &env), Target::Empty);
        // 2 つ選ぶと外接ボックスのハンドルが出る（内側では物のまま）
        doc.selection = [0, 1].into();
        assert_eq!(locate(&doc, (2.0, 1.5), &env), Target::Object(0));
        assert_eq!(
            locate(&doc, (4.0, 1.5), &env),
            Target::MultiHandle(Handle::SE)
        );
        // 保持のみの物を 1 つ選んでもハンドルは出ない
        let mut doc = doc_of(vec![locked([1.0, 1.0, 2.0, 2.0])]);
        doc.selection = [0].into();
        assert_eq!(locate(&doc, (2.0, 2.0), &env), Target::Object(0));
    }

    #[test]
    fn place_point_snaps_to_grid_only_when_enabled() {
        let frame = card_frame(&Template::default());
        let mut env = env_with(&frame, NO_MODS);
        assert_eq!(place_point((1.04, 2.06), &env), (1.04, 2.06));
        env.snap.grid_on = true;
        let (x, y) = place_point((1.04, 2.06), &env);
        assert!((x - 1.0).abs() < 1e-9 && (y - 2.1).abs() < 1e-9);
    }

    // ----- 押す -----

    #[test]
    fn press_with_a_tool_starts_placing() {
        let frame = card_frame(&Template::default());
        let mut env = env_with(&frame, NO_MODS);
        env.snap.grid_on = true;
        let mut doc = doc_of(two_and_picture());
        let out = press(&mut doc, Tool::Picture, (1.04, 2.06), &env);
        assert!(out.status.is_none());
        match out.drag {
            Some(Drag::Place { tool, start }) => {
                assert_eq!(tool, Tool::Picture);
                assert!((start.0 - 1.0).abs() < 1e-9 && (start.1 - 2.1).abs() < 1e-9);
            }
            _ => panic!("配置の操作になるはず"),
        }
        assert!(!doc.dirty, "押しただけでは文書を変えない");
    }

    #[test]
    fn press_on_a_handle_starts_resizing_with_one_undo_step() {
        let frame = card_frame(&Template::default());
        let env = env_with(&frame, NO_MODS);
        let mut doc = doc_of(two_and_picture());
        doc.selection = [0].into();
        let out = press(&mut doc, Tool::Select, (2.0, 1.5), &env);
        match out.drag {
            Some(Drag::Resize { idx, handle, orig }) => {
                assert_eq!((idx, handle), (0, Handle::SE));
                assert_rect(orig, [1.0, 1.0, 2.0, 1.5]);
            }
            _ => panic!("大きさ変更になるはず"),
        }
        assert!(doc.can_undo() && doc.dirty);
    }

    #[test]
    fn press_on_an_object_selects_and_prepares_a_move() {
        let frame = card_frame(&Template::default());
        // (押す前の選択, 修飾キー, 押した後の選択, 動かす物)
        let cases: [PressCase; 5] = [
            (&[], NO_MODS, &[0], &[0]),
            (&[1], NO_MODS, &[0], &[0]),
            // Shift・Ctrl は、選択に加えて、まとめて動かす
            (&[1], SHIFT, &[0, 1], &[0, 1]),
            (&[1], CTRL, &[0, 1], &[0, 1]),
            // すでに選んでいる物を押すと、選択はそのまま（まとめて動かす）
            (&[0, 1], NO_MODS, &[0, 1], &[0, 1]),
        ];
        for (before, mods, after, moving) in cases {
            let mut doc = doc_of(two_and_picture());
            doc.selection = before.iter().copied().collect();
            let env = env_with(&frame, mods);
            let out = press(&mut doc, Tool::Select, (1.5, 1.25), &env);
            assert_eq!(
                doc.selection,
                after.iter().copied().collect(),
                "{before:?} shift={} ctrl={}",
                mods.shift,
                mods.toggle
            );
            match out.drag {
                Some(Drag::Move { start, origin }) => {
                    assert_eq!(start, (1.5, 1.25));
                    let ks: Vec<usize> = origin.iter().map(|(k, _)| *k).collect();
                    assert_eq!(ks, moving);
                }
                _ => panic!("移動になるはず"),
            }
            assert!(doc.can_undo());
        }
    }

    #[test]
    fn press_on_a_locked_object_only_reports_status() {
        let frame = card_frame(&Template::default());
        let env = env_with(&frame, NO_MODS);
        let mut doc = doc_of(vec![locked([1.0, 1.0, 2.0, 2.0])]);
        let out = press(&mut doc, Tool::Select, (1.5, 1.5), &env);
        assert!(out.drag.is_none());
        assert!(
            out.status
                .as_deref()
                .is_some_and(|s| s.contains("本体の形式のまま"))
        );
        assert!(!doc.dirty && !doc.can_undo());
        assert_eq!(doc.selection, [0].into(), "選択はされる");
    }

    #[test]
    fn press_with_alt_duplicates_the_selection() {
        let frame = card_frame(&Template::default());
        let env = env_with(&frame, ALT);
        let mut doc = doc_of(two_and_picture());
        doc.selection = [0, 1].into();
        let out = press(&mut doc, Tool::Select, (1.5, 1.25), &env);
        assert_eq!(doc.template.objects.len(), 5);
        assert_eq!(doc.selection, [3, 4].into(), "複製した側を選ぶ");
        match out.drag {
            Some(Drag::Move { origin, .. }) => {
                let ks: Vec<usize> = origin.iter().map(|(k, _)| *k).collect();
                assert_eq!(ks, vec![3, 4]);
            }
            _ => panic!("移動になるはず"),
        }
        assert_rect(doc.template.objects[0].rect, [1.0, 1.0, 2.0, 1.5]);
    }

    #[test]
    fn press_on_empty_space_starts_marquee_and_clears_unless_shift_or_ctrl() {
        let frame = card_frame(&Template::default());
        for (mods, kept) in [
            (NO_MODS, vec![]),
            (SHIFT, vec![0usize]),
            (CTRL, vec![0usize]),
        ] {
            let env = env_with(&frame, mods);
            let mut doc = doc_of(two_and_picture());
            doc.selection = [0].into();
            let out = press(&mut doc, Tool::Select, (1.5, 3.0), &env);
            assert!(matches!(out.drag, Some(Drag::Marquee { start }) if start == (1.5, 3.0)));
            assert_eq!(doc.selection, kept.into_iter().collect());
            assert!(!doc.dirty);
        }
    }

    // ----- 動かす -----

    #[test]
    fn drag_move_applies_delta_to_all_and_reports_status() {
        let frame = card_frame(&Template::default());
        let env = env_with(&frame, NO_MODS);
        let mut doc = doc_of(two_and_picture());
        let origin = [
            (0, doc.template.objects[0].rect),
            (1, doc.template.objects[1].rect),
        ];
        let mut d = move_drag(&origin, (1.5, 1.25));
        let fx = drag(&mut doc, &mut d, (0.0, 0.0), (2.0, 1.55), &env);
        assert_rect(doc.template.objects[0].rect, [1.5, 1.3, 2.5, 1.8]);
        assert_rect(doc.template.objects[1].rect, [3.5, 1.3, 4.5, 1.8]);
        assert_rect(doc.template.objects[2].rect, [5.0, 1.0, 6.0, 2.0]);
        assert_eq!(fx.status.as_deref(), Some("移動 +12.7 mm, +7.6 mm"));
        assert!(fx.guides_x.is_empty() && fx.guides_y.is_empty() && fx.pan.is_none());
        // 元の位置からの差で決まるので、同じ点を続けて渡しても進み続けない
        drag(&mut doc, &mut d, (0.0, 0.0), (2.0, 1.55), &env);
        assert_rect(doc.template.objects[0].rect, [1.5, 1.3, 2.5, 1.8]);
    }

    #[test]
    fn drag_move_with_shift_locks_to_the_dominant_axis() {
        let frame = card_frame(&Template::default());
        let env = env_with(&frame, SHIFT);
        let cases = [
            ((2.0, 1.5), [1.5, 1.0, 2.5, 1.5]),
            ((1.6, 2.5), [1.0, 2.25, 2.0, 2.75]),
        ];
        for (to, expected) in cases {
            let mut doc = doc_of(two_and_picture());
            let origin = [(0, doc.template.objects[0].rect)];
            let mut d = move_drag(&origin, (1.5, 1.25));
            drag(&mut doc, &mut d, (0.0, 0.0), to, &env);
            assert_rect(doc.template.objects[0].rect, expected);
        }
    }

    #[test]
    fn drag_move_snaps_to_neighbors_with_guides_or_to_grid() {
        let frame = card_frame(&Template::default());
        let mut env = env_with(&frame, NO_MODS);
        env.snap.objects_on = true;
        let mut doc = doc_of(two_and_picture());
        let origin = [(0, doc.template.objects[0].rect)];
        let mut d = move_drag(&origin, (1.5, 1.25));
        // 右端 2.0 → 2.96。隣の左端 3.0 に吸い付き、ガイドを返す
        let fx = drag(&mut doc, &mut d, (0.0, 0.0), (2.46, 1.25), &env);
        assert_rect(doc.template.objects[0].rect, [2.0, 1.0, 3.0, 1.5]);
        assert_eq!(fx.guides_x, vec![3.0]);
        // 物に吸着しない所では方眼へ
        let mut env = env_with(&frame, NO_MODS);
        env.snap.grid_on = true;
        let mut doc = doc_of(vec![cap([1.0, 1.0, 2.0, 1.5])]);
        let origin = [(0, doc.template.objects[0].rect)];
        let mut d = move_drag(&origin, (1.5, 1.25));
        let fx = drag(&mut doc, &mut d, (0.0, 0.0), (1.74, 1.43), &env);
        let r = doc.template.objects[0].rect;
        assert!(((r[0] / 0.1).round() * 0.1 - r[0]).abs() < 1e-9, "{r:?}");
        assert!(((r[1] / 0.1).round() * 0.1 - r[1]).abs() < 1e-9, "{r:?}");
        assert!(fx.guides_x.is_empty() && fx.guides_y.is_empty());
    }

    #[test]
    fn drag_resize_moves_only_the_grabbed_edges() {
        let frame = card_frame(&Template::default());
        let env = env_with(&frame, NO_MODS);
        let orig = [1.0, 1.0, 2.0, 1.5];
        // (ハンドル, 動かし先, 期待)
        let cases = [
            (Handle::SE, (2.5, 2.2), [1.0, 1.0, 2.5, 2.2]),
            (Handle::NW, (0.5, 0.5), [0.5, 0.5, 2.0, 1.5]),
            (Handle::N, (9.0, 0.5), [1.0, 0.5, 2.0, 1.5]),
            (Handle::S, (9.0, 2.3), [1.0, 1.0, 2.0, 2.3]),
            (Handle::E, (3.0, 9.0), [1.0, 1.0, 3.0, 1.5]),
            (Handle::W, (0.5, 9.0), [0.5, 1.0, 2.0, 1.5]),
            (Handle::NE, (3.0, 0.5), [1.0, 0.5, 3.0, 1.5]),
            (Handle::SW, (0.5, 2.3), [0.5, 1.0, 2.0, 2.3]),
        ];
        for (handle, to, expected) in cases {
            let mut doc = doc_of(vec![cap(orig)]);
            let mut d = Drag::Resize {
                idx: 0,
                handle,
                orig,
            };
            let fx = drag(&mut doc, &mut d, (0.0, 0.0), to, &env);
            assert_rect(doc.template.objects[0].rect, expected);
            let r = doc.template.objects[0].rect;
            let want = format!(
                "幅 {:.1} mm × 高さ {:.1} mm",
                (r[2] - r[0]) * MM_PER_INCH,
                (r[3] - r[1]) * MM_PER_INCH
            );
            assert_eq!(fx.status.as_deref(), Some(want.as_str()), "{handle:?}");
        }
    }

    #[test]
    fn drag_resize_keeps_at_least_one_millimetre() {
        let frame = card_frame(&Template::default());
        let env = env_with(&frame, NO_MODS);
        let orig = [1.0, 1.0, 2.0, 1.5];
        let min = 1.0 / MM_PER_INCH;
        for (handle, to) in [(Handle::SE, (0.2, 0.2)), (Handle::NW, (9.0, 9.0))] {
            let mut doc = doc_of(vec![cap(orig)]);
            let mut d = Drag::Resize {
                idx: 0,
                handle,
                orig,
            };
            drag(&mut doc, &mut d, (0.0, 0.0), to, &env);
            let r = doc.template.objects[0].rect;
            assert!(
                r[2] - r[0] >= min - 1e-9 && r[3] - r[1] >= min - 1e-9,
                "{r:?}"
            );
        }
    }

    #[test]
    fn drag_resize_snaps_the_edge_and_returns_the_guide() {
        let frame = card_frame(&Template::default());
        let mut env = env_with(&frame, NO_MODS);
        env.snap.objects_on = true;
        let mut doc = doc_of(two_and_picture());
        let mut d = Drag::Resize {
            idx: 0,
            handle: Handle::E,
            orig: [1.0, 1.0, 2.0, 1.5],
        };
        let fx = drag(&mut doc, &mut d, (0.0, 0.0), (2.97, 1.25), &env);
        assert_rect(doc.template.objects[0].rect, [1.0, 1.0, 3.0, 1.5]);
        assert_eq!(fx.guides_x, vec![3.0]);
    }

    #[test]
    fn drag_pan_reports_screen_delta_and_remembers_last() {
        let frame = card_frame(&Template::default());
        let env = env_with(&frame, NO_MODS);
        let mut doc = doc_of(vec![]);
        let mut d = Drag::Pan { last: (10.0, 20.0) };
        let fx = drag(&mut doc, &mut d, (15.0, 18.0), (0.0, 0.0), &env);
        assert_eq!(fx.pan, Some((5.0, -2.0)));
        let fx = drag(&mut doc, &mut d, (15.0, 18.0), (0.0, 0.0), &env);
        assert_eq!(fx.pan, Some((0.0, 0.0)));
        assert!(!doc.dirty);
    }

    #[test]
    fn drag_marquee_and_place_leave_the_document_alone() {
        let frame = card_frame(&Template::default());
        let env = env_with(&frame, NO_MODS);
        let mut doc = doc_of(two_and_picture());
        let before = doc.template.clone();
        for mut d in [
            Drag::Marquee { start: (0.0, 0.0) },
            Drag::Place {
                tool: Tool::Label,
                start: (0.0, 0.0),
            },
        ] {
            let fx = drag(&mut doc, &mut d, (1.0, 1.0), (1.0, 1.0), &env);
            assert!(fx.status.is_none() && fx.pan.is_none());
        }
        assert_eq!(doc.template, before);
    }

    // ----- 離す -----

    #[test]
    fn release_marquee_adds_only_fully_enclosed_objects() {
        let frame = card_frame(&Template::default());
        let env = env_with(&frame, NO_MODS);
        let mut tool = Tool::Select;
        // 終点が始点より左上でも同じ範囲になる
        for (start, end) in [((0.5, 0.5), (4.5, 2.5)), ((4.5, 2.5), (0.5, 0.5))] {
            let mut doc = doc_of(two_and_picture());
            doc.selection = [2].into();
            release(
                &mut doc,
                Drag::Marquee { start },
                Some(end),
                &mut tool,
                &env,
            );
            assert_eq!(doc.selection, [0, 1, 2].into(), "既存の選択に足す");
        }
        // 部分的にかかっただけの物は含めない
        let mut doc = doc_of(two_and_picture());
        release(
            &mut doc,
            Drag::Marquee { start: (1.5, 0.5) },
            Some((4.5, 2.5)),
            &mut tool,
            &env,
        );
        assert_eq!(doc.selection, [1].into());
        // 離した位置が分からなければ何もしない
        let mut doc = doc_of(two_and_picture());
        release(
            &mut doc,
            Drag::Marquee { start: (0.0, 0.0) },
            None,
            &mut tool,
            &env,
        );
        assert!(doc.selection.is_empty());
    }

    #[test]
    fn release_place_adds_an_object_and_returns_to_select() {
        let frame = card_frame(&Template::default());
        let env = env_with(&frame, NO_MODS);
        let mut tool = Tool::Picture;
        let mut doc = doc_of(vec![]);
        let d = Drag::Place {
            tool: Tool::Picture,
            start: (1.0, 1.0),
        };
        release(&mut doc, d, Some((3.0, 2.0)), &mut tool, &env);
        assert_eq!(doc.template.objects.len(), 1);
        assert_rect(doc.template.objects[0].rect, [1.0, 1.0, 3.0, 2.0]);
        assert_eq!(tool, Tool::Select);
        // 離した位置が分からなければ置かず、ツールもそのまま
        let mut tool = Tool::Label;
        let mut doc = doc_of(vec![]);
        let d = Drag::Place {
            tool: Tool::Label,
            start: (1.0, 1.0),
        };
        release(&mut doc, d, None, &mut tool, &env);
        assert!(doc.template.objects.is_empty());
        assert_eq!(tool, Tool::Label);
    }

    #[test]
    fn release_of_move_resize_and_pan_ends_the_undo_coalescing() {
        let frame = card_frame(&Template::default());
        let env = env_with(&frame, NO_MODS);
        let mut tool = Tool::Select;
        let drags = [
            Drag::Move {
                start: (0.0, 0.0),
                origin: vec![],
            },
            Drag::Resize {
                idx: 0,
                handle: Handle::E,
                orig: [0.0; 4],
            },
            Drag::Pan { last: (0.0, 0.0) },
        ];
        for d in drags {
            let mut doc = doc_of(vec![cap([0.0, 0.0, 1.0, 1.0])]);
            doc.select_all();
            doc.move_selected(0.1, 0.0, Some("k"));
            doc.move_selected(0.1, 0.0, Some("k"));
            release(&mut doc, d, None, &mut tool, &env);
            doc.move_selected(0.1, 0.0, Some("k"));
            let mut steps = 0;
            while doc.can_undo() {
                doc.undo();
                steps += 1;
            }
            assert_eq!(steps, 2, "区切られて別の 1 段になる");
        }
    }

    // ----- クリック -----

    #[test]
    fn click_with_a_tool_places_default_size_at_the_point() {
        let frame = card_frame(&Template::default());
        let env = env_with(&frame, NO_MODS);
        let mut tool = Tool::Value;
        let mut doc = doc_of(vec![]);
        click(&mut doc, &mut tool, (1.0, 1.0), &env);
        assert_eq!(doc.template.objects.len(), 1);
        let (w, h) = default_size(Tool::Value, &TableSpec::default());
        assert_rect(doc.template.objects[0].rect, [1.0, 1.0, 1.0 + w, 1.0 + h]);
        assert_eq!(tool, Tool::Select);
    }

    #[test]
    fn click_selection_rules() {
        let frame = card_frame(&Template::default());
        // (押す前の選択, 位置, 修飾キー, 押した後の選択)。選択は直接入れているので、起点はない
        let cases: [ClickCase; 10] = [
            (&[], (1.5, 1.25), NO_MODS, &[0]),
            (&[0], (3.5, 1.25), NO_MODS, &[1]),
            // Ctrl は、その部品だけを選択に加える・外す
            (&[0], (3.5, 1.25), CTRL, &[0, 1]),
            (&[0, 1], (3.5, 1.25), CTRL, &[0]),
            (&[0, 1], (3.5, 1.25), NO_MODS, &[1]),
            // 何も無い所: 修飾なしは選択を外す。Shift・Ctrl は、選択を保つ
            (&[0], (1.5, 3.0), NO_MODS, &[]),
            (&[0], (1.5, 3.0), CTRL, &[0]),
            (&[0], (1.5, 3.0), SHIFT, &[0]),
            // 起点がないときの Shift は、ふつうのクリック
            (&[0], (3.5, 1.25), SHIFT, &[1]),
            (&[0], (3.5, 1.25), CTRL_SHIFT, &[0, 1]),
        ];
        for (before, p, mods, after) in cases {
            let env = env_with(&frame, mods);
            let mut doc = doc_of(two_and_picture());
            doc.selection = before.iter().copied().collect();
            let mut tool = Tool::Select;
            click(&mut doc, &mut tool, p, &env);
            assert_eq!(
                doc.selection,
                after.iter().copied().collect(),
                "{before:?} {p:?} shift={} ctrl={}",
                mods.shift,
                mods.toggle
            );
            assert!(!doc.dirty, "選択は文書の変更ではない");
        }
    }

    /// 2×2 の表（0〜3）、離れた写真枠（4）、表の下の部品（5）
    fn table_and_picture() -> Vec<Object> {
        vec![
            cap([0.0, 0.0, 1.0, 0.5]),
            cap([1.0, 0.0, 2.0, 0.5]),
            cap([0.0, 0.5, 1.0, 1.0]),
            cap([1.0, 0.5, 2.0, 1.0]),
            pic([3.0, 0.0, 4.0, 2.0]),
            cap([0.0, 1.5, 1.0, 2.0]),
        ]
    }

    /// 部品の真ん中の点
    fn center(objects: &[Object], i: usize) -> Pt {
        let n = objects[i].normalized();
        ((n[0] + n[2]) / 2.0, (n[1] + n[3]) / 2.0)
    }

    #[test]
    fn shift_click_selects_the_parts_inside_the_span_from_the_anchor() {
        let frame = card_frame(&Template::default());
        // (名前, クリック列 (部品の番号, 修飾キー), 最後の選択)
        type Case<'a> = (&'a str, Vec<(usize, Mods)>, &'a [usize]);
        let cases: Vec<Case> = vec![
            (
                "起点と押した部品を対角とする矩形の中の部品",
                vec![(0, NO_MODS), (3, SHIFT)],
                &[0, 1, 2, 3],
            ),
            ("同じ行（上段）", vec![(0, NO_MODS), (1, SHIFT)], &[0, 1]),
            ("同じ列（左）", vec![(0, NO_MODS), (2, SHIFT)], &[0, 2]),
            (
                "逆向きにも伸ばせる",
                vec![(3, NO_MODS), (0, SHIFT)],
                &[0, 1, 2, 3],
            ),
            (
                "矩形で囲まれる 4 つだけ（離れた写真枠は含めない）",
                vec![(1, NO_MODS), (2, SHIFT)],
                &[0, 1, 2, 3],
            ),
            (
                "離れた部品までは、間の部品もまとめて",
                vec![(0, NO_MODS), (5, SHIFT)],
                &[0, 2, 5],
            ),
            (
                "起点は動かない（もう一度 Shift で、範囲だけ変わる）",
                vec![(0, NO_MODS), (3, SHIFT), (1, SHIFT)],
                &[0, 1],
            ),
            (
                "Ctrl で押した部品が起点になる",
                vec![(0, NO_MODS), (5, CTRL), (2, SHIFT)],
                &[2, 5],
            ),
            (
                "Ctrl+Shift は、範囲を選択に加える",
                vec![(0, NO_MODS), (5, CTRL), (2, CTRL_SHIFT)],
                &[0, 2, 5],
            ),
            (
                "起点がないときの Shift は、ふつうのクリック",
                vec![(3, SHIFT)],
                &[3],
            ),
        ];
        for (name, clicks, want) in cases {
            let objects = table_and_picture();
            let mut doc = doc_of(objects.clone());
            let mut tool = Tool::Select;
            for (i, mods) in clicks {
                click(
                    &mut doc,
                    &mut tool,
                    center(&objects, i),
                    &env_with(&frame, mods),
                );
            }
            assert_eq!(doc.selection, want.iter().copied().collect(), "{name}");
        }
    }

    #[test]
    fn double_click_routes_caption_table_and_cm_value() {
        let frame = card_frame(&Template::default());
        let env = env_with(&frame, NO_MODS);
        // 単一文字項目はテキストフォーカス
        let mut doc = doc_of(two_and_picture());
        assert_eq!(
            double_click(&mut doc, (3.5, 1.25), &env),
            DoubleClickResult::FocusProps
        );
        assert_eq!(doc.selection, [1].into());
        // 写真枠と空白は何もしない
        let mut doc = doc_of(two_and_picture());
        assert_eq!(
            double_click(&mut doc, (5.5, 1.5), &env),
            DoubleClickResult::None,
            "写真枠"
        );
        assert!(doc.selection.is_empty());
        assert_eq!(
            double_click(&mut doc, (0.2, 3.0), &env),
            DoubleClickResult::None,
            "何も無い所"
        );

        // 2 行以上連続する表組は表組全体を選択して EditTable を返す
        let mut doc_tbl = Document::new(Template::default(), "tbl", None);
        doc_tbl.add_field_table(&["工種".into(), "種別".into()], [1.0, 1.0, 4.0, 2.0], 0.35);
        doc_tbl.selection.clear();
        let res = double_click(&mut doc_tbl, (2.5, 1.25), &env);
        let DoubleClickResult::EditTable(region) = res else {
            panic!("expected EditTable, got {res:?}");
        };
        assert_eq!(region.fields, vec!["工種", "種別"]);
        assert_eq!(region.label_pct, 35);
        assert_eq!(doc_tbl.selection, [0, 1, 2, 3].into());

        // 施工管理値は FocusProps を返す
        let mut doc_cm = Document::new(Template::default(), "cm", None);
        doc_cm.add_cm_value([1.0, 1.0, 3.0, 2.0]);
        doc_cm.selection.clear();
        assert_eq!(
            double_click(&mut doc_cm, (2.0, 1.5), &env),
            DoubleClickResult::FocusProps
        );
        assert_eq!(doc_cm.selection, [0].into());
    }

    #[test]
    fn secondary_click_selects_unselected_object_only() {
        let frame = card_frame(&Template::default());
        let env = env_with(&frame, NO_MODS);
        let mut doc = doc_of(two_and_picture());
        doc.selection = [0].into();
        secondary_click(&mut doc, (3.5, 1.25), &env);
        assert_eq!(doc.selection, [1].into());
        // 選択済みの物の上では、複数選択を保つ
        doc.selection = [0, 1].into();
        secondary_click(&mut doc, (3.5, 1.25), &env);
        assert_eq!(doc.selection, [0, 1].into());
        // 何も無い所では変えない
        secondary_click(&mut doc, (0.2, 3.0), &env);
        assert_eq!(doc.selection, [0, 1].into());
    }

    #[test]
    fn multi_resize_scales_selection_proportionally_in_one_undo_step() {
        let frame = card_frame(&Template::default());
        let env = env_with(&frame, NO_MODS);
        let cap =
            |r: [f64; 4]| Object::new(Body::Caption(CaptionBody::new("x", "工種", false, 12)), r);
        let objs = vec![
            cap([1.0, 1.0, 2.0, 1.5]),
            cap([2.0, 1.0, 4.0, 1.5]),
            cap([1.0, 1.5, 2.0, 2.0]),
            cap([2.0, 1.5, 4.0, 2.0]),
        ];
        let orig_rects: Vec<[f64; 4]> = objs.iter().map(|o| o.rect).collect();
        let mut doc = doc_of(objs);
        doc.selection = [0, 1, 2, 3].into();

        // 外接ボックス [1.0, 1.0, 4.0, 2.0] の SE ハンドル (4.0, 2.0) を (7.0, 2.5) へドラッグ（幅 2 倍・高さ 1.5 倍）
        let mut d = press(&mut doc, Tool::Select, (4.0, 2.0), &env)
            .drag
            .expect("multi resize drag");
        let fx = drag(&mut doc, &mut d, (0.0, 0.0), (7.0, 2.5), &env);
        assert!(fx.status.is_some());
        let mut tool = Tool::Select;
        release(&mut doc, d, Some((7.0, 2.5)), &mut tool, &env);

        // 左列は幅 1.0 -> 2.0（[1.0, 3.0]）、右列は幅 2.0 -> 4.0（[3.0, 7.0]）、隙間ゼロ
        assert!((doc.template.objects[0].rect[2] - 3.0).abs() < 1e-9);
        assert!((doc.template.objects[1].rect[0] - 3.0).abs() < 1e-9);
        assert!((doc.template.objects[1].rect[2] - 7.0).abs() < 1e-9);
        assert!((doc.template.objects[2].rect[1] - 1.75).abs() < 1e-9);
        assert!((doc.template.objects[3].rect[3] - 2.5).abs() < 1e-9);

        // Undo 1 回で 4 部品すべて元に戻る
        doc.undo();
        for (i, orig) in orig_rects.iter().enumerate() {
            assert_eq!(doc.template.objects[i].rect, *orig);
        }
    }

    #[test]
    fn column_divider_drag_moves_contiguous_table_rows_and_clamps() {
        let frame = card_frame(&Template::default());
        let env = env_with(&frame, NO_MODS);
        let label = |r: [f64; 4]| {
            Object::new(
                Body::Caption(CaptionBody::new("工種", "工種", false, 12)),
                r,
            )
        };
        let value =
            |r: [f64; 4]| Object::new(Body::Caption(CaptionBody::new("", "工種", true, 12)), r);
        let objs = vec![
            // 上の表組（2 行連続、境界 x = 2.0）
            label([1.0, 1.0, 2.0, 1.5]),
            value([2.0, 1.0, 4.0, 1.5]),
            label([1.0, 1.5, 2.0, 2.0]),
            value([2.0, 1.5, 4.0, 2.0]),
            // 離れた下の別表組（同じ境界 x = 2.0、行間 > 2 mm）
            label([1.0, 3.0, 2.0, 3.5]),
            value([2.0, 3.0, 4.0, 3.5]),
        ];
        let mut doc = doc_of(objs);

        // 未選択で上の表組の境界 (2.0, 1.25) を 2.5 へドラッグ
        let mut d = press(&mut doc, Tool::Select, (2.0, 1.25), &env)
            .drag
            .expect("column divider drag");
        let fx = drag(&mut doc, &mut d, (0.0, 0.0), (2.5, 1.25), &env);
        assert!(
            fx.status
                .as_deref()
                .is_some_and(|s| s.contains("列の区切り"))
        );
        // 極端に左へ引いても最小セル幅（3 mm）でクランプ
        drag(&mut doc, &mut d, (0.0, 0.0), (0.5, 1.25), &env);
        let min_x = 1.0 + 3.0 / MM_PER_INCH;
        assert!((doc.template.objects[0].rect[2] - min_x).abs() < 1e-9);
        assert!((doc.template.objects[1].rect[0] - min_x).abs() < 1e-9);
        // 2.5 に戻して離す
        drag(&mut doc, &mut d, (0.0, 0.0), (2.5, 1.25), &env);
        let mut tool = Tool::Select;
        release(&mut doc, d, Some((2.5, 1.25)), &mut tool, &env);

        // 上の 2 行だけ 2.5 に動き、離れた下の行は 2.0 のまま
        assert!((doc.template.objects[0].rect[2] - 2.5).abs() < 1e-9);
        assert!((doc.template.objects[1].rect[0] - 2.5).abs() < 1e-9);
        assert!((doc.template.objects[2].rect[2] - 2.5).abs() < 1e-9);
        assert!((doc.template.objects[3].rect[0] - 2.5).abs() < 1e-9);
        assert!((doc.template.objects[4].rect[2] - 2.0).abs() < 1e-9);
        assert!((doc.template.objects[5].rect[0] - 2.0).abs() < 1e-9);

        // Undo 1 回で元に戻る
        doc.undo();
        assert!((doc.template.objects[0].rect[2] - 2.0).abs() < 1e-9);
        assert!((doc.template.objects[2].rect[2] - 2.0).abs() < 1e-9);
    }

    #[test]
    fn adjacent_fixed_labels_are_not_treated_as_column_divider() {
        let frame = card_frame(&Template::default());
        let env = env_with(&frame, NO_MODS);
        let fixed =
            |r: [f64; 4]| Object::new(Body::Caption(CaptionBody::new("見出し", "", false, 12)), r);
        let mut doc = doc_of(vec![
            fixed([1.0, 1.0, 2.0, 1.5]),
            fixed([2.0, 1.0, 4.0, 1.5]),
        ]);

        // 未選択で継ぎ目をドラッグしても列境界にならず通常の移動になる
        let d = press(&mut doc, Tool::Select, (2.0, 1.25), &env).drag;
        assert!(matches!(d, Some(Drag::Move { .. })));

        // 複数選択でも固定文字同士の継ぎ目は列境界にならない
        doc.selection = [0, 1].into();
        assert!(!matches!(
            locate(&doc, (2.0, 1.25), &env),
            Target::ColumnDivider(_)
        ));

        // 固定文字（field 空）と独立した項目値（「写真タイトル」）が隣接しても列境界にならず部品移動になる
        let value = Object::new(
            Body::Caption(CaptionBody::new("", "写真タイトル", true, 12)),
            [2.0, 1.0, 4.0, 1.5],
        );
        let mut doc_mixed = doc_of(vec![fixed([1.0, 1.0, 2.0, 1.5]), value]);
        let d_mixed = press(&mut doc_mixed, Tool::Select, (2.0, 1.25), &env).drag;
        assert!(matches!(d_mixed, Some(Drag::Move { .. })));
    }
}

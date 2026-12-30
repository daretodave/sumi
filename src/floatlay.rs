//! float: layout integration (child of `standards`). Taffy places the floats and clears; this module makes the inline
//! formatting contexts aware of them: after a layout pass it collects, for every IFC, the floats of its block formatting
//! context that precede it, and re-runs layout until the exclusions stop changing.

use super::*;
use crate::float::*;
use std::collections::HashSet;

type Flt = HashMap<usize, (f32, Vec<Excl>)>;

pub fn doc_has_floats(styles: &[Option<Rc<Style>>]) -> bool {
    styles.iter().flatten().any(|s| s.flt.as_ref().is_some_and(|f| f.float.is_some()))
}

pub fn new_map() -> Flt {
    HashMap::new()
}

fn margin_px(s: &Style) -> [f32; 4] {
    [px(s.margin[0]), px(s.margin[1]), px(s.margin[2]), px(s.margin[3])]
}

fn excl_of(cx: &Cx, c: usize, ox: f32, oy: f32) -> Option<Excl> {
    let b = &cx.b.boxes[c];
    let f = b.style.flt.as_ref()?;
    let side = f.float?;
    let m = margin_px(&b.style);
    let (x, y) = (ox, oy);
    let border = R { x0: x, y0: y, x1: x + b.w, y1: y + b.h };
    let margin = R { x0: x - m[3], y0: y - m[0], x1: x + b.w + m[1], y1: y + b.h + m[2] };
    let padding = R { x0: border.x0 + b.border[3], y0: border.y0 + b.border[0], x1: border.x1 - b.border[1], y1: border.y1 - b.border[2] };
    let content = R { x0: padding.x0 + b.padding[3], y0: padding.y0 + b.padding[0], x1: padding.x1 - b.padding[1], y1: padding.y1 - b.padding[2] };
    let refr = match f.refbox {
        RefBox::Margin => margin,
        RefBox::Border => border,
        RefBox::Padding => padding,
        RefBox::Content => content,
    };
    let sm = match f.shape_margin {
        Len::Px(p) => p,
        Len::Pct(p) => p * b.w / 100.0,
        _ => 0.0,
    };
    // Without a basic shape the float area is the reference box itself.
    let (margin, refr) = if matches!(f.geom, Geom::None) { (refr, refr) } else { (margin, refr) };
    Some(Excl { side, margin, refr, geom: Rc::new((f.geom.clone(), sm)) })
}

fn is_bfc(tree: &TaffyTree<usize>, node: TNode) -> bool {
    match tree.style(node) {
        Ok(st) => st.display != taffy::Display::Block || st.overflow.x != taffy::Overflow::Visible || st.overflow.y != taffy::Overflow::Visible || st.position == taffy::Position::Absolute,
        Err(_) => true,
    }
}

type Found = Vec<(usize, Vec<Excl>)>;

#[allow(clippy::too_many_arguments)]
/// `mine`: the boxes of this Taffy tree. Boxes of a table's private trees hang below its leaf and have foreign node ids.
fn walk(cx: &Cx, tree: &TaffyTree<usize>, mine: &HashSet<usize>, i: usize, ox: f32, oy: f32, floats: &mut Vec<Excl>, out: &mut Found) {
    let kids = cx.b.boxes[i].children.clone();
    for c in kids.into_iter().filter(|c| mine.contains(c)) {
        let b = &cx.b.boxes[c];
        let (cx0, cy0) = (ox + b.x, oy + b.y);
        if cx.ifc.contains_key(&c) {
            let rel: Vec<Excl> = floats.iter().map(|e| e.translated(-cx0, -cy0)).collect();
            out.push((c, rel));
        } else if let Some(e) = excl_of(cx, c, cx0, cy0) {
            floats.push(e);
            walk(cx, tree, mine, c, cx0, cy0, &mut vec![], out);
        } else if is_bfc(tree, b.node) {
            walk(cx, tree, mine, c, cx0, cy0, &mut vec![], out);
        } else {
            walk(cx, tree, mine, c, cx0, cy0, floats, out);
        }
    }
}

/// Recomputes the exclusions of every IFC under `root`; returns true if any changed (those IFCs are marked dirty).
fn update(cx: &mut Cx, tree: &mut TaffyTree<usize>, mine: &HashSet<usize>, root: usize) -> bool {
    let mut out = vec![];
    walk(cx, tree, mine, root, 0.0, 0.0, &mut vec![], &mut out);
    let mut changed = false;
    for (c, ex) in out {
        let w = cx.b.boxes[c].w;
        let old = cx.flt.get(&c);
        let same = match old {
            Some((ow, oe)) => (ow - w).abs() < 0.01 && oe.len() == ex.len() && oe.iter().zip(ex.iter()).all(|(a, b)| a.same(b)),
            None => ex.is_empty(),
        };
        if same {
            continue;
        }
        changed = true;
        if ex.is_empty() {
            cx.flt.remove(&c);
        } else {
            cx.flt.insert(c, (w, ex));
        }
        if let Some(d) = cx.ifc.get_mut(&c) {
            d.cache = None;
        }
        let node = cx.b.boxes[c].node;
        let _ = tree.mark_dirty(node);
    }
    changed
}

/// Runs the layout of a tree until the float exclusions of its inline contexts are stable.
pub fn settle(cx: &mut Cx, tree: &mut TaffyTree<usize>, root: usize, root_node: TNode, avail: Size<AvailableSpace>, members: &[usize]) {
    if !cx.has_floats {
        return;
    }
    let mine: HashSet<usize> = members.iter().copied().collect();
    for _ in 0..14 {
        read_members(cx, tree, members);
        if !update(cx, tree, &mine, root) {
            return;
        }
        run_tree(cx, tree, root_node, avail);
    }
    read_members(cx, tree, members);
}

/// Per-line slots of an IFC when floats intrude on it.
pub fn slots(cx: &Cx, idx: usize, width: Option<f32>, atoms: &[Atom], ars: &[AR], d: &IfcData) -> Option<Vec<LineSlot>> {
    let w = width?;
    let (fw, ex) = cx.flt.get(&idx)?;
    if (fw - w).abs() > 0.5 || ex.is_empty() {
        return None;
    }
    let strut = d.strut;
    let est = |sl: &[Atom]| -> f32 {
        let (mut top, mut bot) = (strut.top_ext, strut.bot_ext);
        for a in sl {
            match a.kind {
                AtomKind::Atomic(k) => {
                    let ar = ars[k];
                    if d.atomics[k].va == VA::Baseline {
                        top = top.max(ar.mt + ar.base);
                        bot = bot.max(ar.h - ar.base + ar.mb);
                    } else {
                        top = top.max(0.0);
                        bot = bot.max(ar.h + ar.mt + ar.mb - top);
                    }
                }
                AtomKind::Start(b) => {
                    let ib = &d.boxes[b];
                    if ib.mode == 0 {
                        top = top.max(ib.shift + ib.mt.top_ext);
                        bot = bot.max(ib.mt.bot_ext - ib.shift);
                    }
                }
                _ => {}
            }
        }
        top + bot
    };
    let lh = strut.lh.max(1.0);
    let mut slot = |y0: f32, need: f32| -> (f32, f32, f32) {
        let mut y = y0;
        for _ in 0..64 {
            let (l, r) = free_span(ex, y, y + lh, w);
            let constrained = l > 0.01 || r < w - 0.01;
            if need <= r - l + 0.01 || !constrained {
                return (l, (r - l).max(0.0), y);
            }
            // move below the nearest float edge that blocks the band
            let next = ex.iter().filter(|e| e.overlaps(y, y + lh)).map(|e| e.margin.y1).fold(f32::INFINITY, f32::min);
            if !next.is_finite() || next <= y {
                return (l, (r - l).max(0.0), y);
            }
            y = next;
        }
        (0.0, w, y)
    };
    Some(break_lines_slots(atoms, &mut slot, &est))
}

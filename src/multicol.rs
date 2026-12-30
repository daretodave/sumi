//! CSS multi-column layout and fragmentation (cargo feature `multicol`).
//!
//! Strategy: the children of a column container are wrapped (at box-build time) in anonymous "flow" boxes
//! (`Z` sizer > `F` flow). After the normal layout, `layout_passes` fixes the flow width to the used column
//! width, re-lays out, finds the column break positions (balancing or filling), and sets the sizer height.
//! `slice_all` then replaces each flow by one clipping box per column holding a copy of the flow subtree
//! shifted up by the column's start, so text lines, backgrounds and borders are sliced for free.
//! `column-span: all` children and absolutely positioned children stay direct children of the container.

use crate::css::{parse_color, parse_len, parse_number, split_top, Len, LenCtx, Rgba};
use crate::layout::{BoxKind, LBox};
use crate::style::{BorderStyle, Position, Style};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Brk {
    #[default]
    Auto,
    Avoid,
    Column,
}

/// All multicol related computed values. Allocated only when an element sets one of them.
#[derive(Clone, Debug)]
pub struct McolStyle {
    pub count: Option<u32>,
    pub width: Option<f32>,
    /// `None` = `normal` (1em).
    pub gap: Option<f32>,
    pub rule_w: f32,
    pub rule_style: BorderStyle,
    /// `None` = currentcolor.
    pub rule_color: Option<Rgba>,
    pub fill_auto: bool,
    pub span_all: bool,
    pub avoid_inside: bool,
    pub before: Brk,
    pub after: Brk,
    pub orphans: Option<u32>,
    pub widows: Option<u32>,
}

impl Default for McolStyle {
    fn default() -> Self {
        McolStyle {
            count: None,
            width: None,
            gap: None,
            rule_w: 3.0,
            rule_style: BorderStyle::None,
            rule_color: None,
            fill_auto: false,
            span_all: false,
            avoid_inside: false,
            before: Brk::Auto,
            after: Brk::Auto,
            orphans: None,
            widows: None,
        }
    }
}

impl McolStyle {
    pub fn is_container(&self) -> bool {
        self.count.is_some() || self.width.is_some()
    }
}

pub fn is_container(s: &Style) -> bool {
    s.mcol.as_ref().is_some_and(|m| m.is_container())
}

// ---------------------------------------------------------------------------------------------
// Parsing
// ---------------------------------------------------------------------------------------------

fn px(l: Option<Len>) -> Option<f32> {
    match l {
        Some(Len::Px(p)) if p >= 0.0 => Some(p),
        _ => None,
    }
}

fn parse_count(t: &str) -> Option<u32> {
    parse_number(t).filter(|n| *n >= 1.0 && n.fract() == 0.0).map(|n| n as u32)
}

fn parse_rule_width(t: &str, lctx: &LenCtx) -> Option<f32> {
    match t {
        "thin" => Some(1.0),
        "medium" => Some(3.0),
        "thick" => Some(5.0),
        _ => px(parse_len(t, lctx)),
    }
}

fn parse_style(t: &str) -> Option<BorderStyle> {
    Some(match t {
        "none" | "hidden" => BorderStyle::None,
        "solid" => BorderStyle::Solid,
        "double" => BorderStyle::Double,
        "groove" => BorderStyle::Groove,
        "ridge" => BorderStyle::Ridge,
        "inset" => BorderStyle::Inset,
        "outset" => BorderStyle::Outset,
        "dashed" => BorderStyle::Dashed,
        "dotted" => BorderStyle::Dotted,
        _ => return None,
    })
}

fn brk(t: &str) -> Brk {
    match t {
        "column" | "always" | "page" | "left" | "right" | "recto" | "verso" => Brk::Column,
        "avoid" | "avoid-column" | "avoid-page" => Brk::Avoid,
        _ => Brk::Auto,
    }
}

/// Style hook: handles the multicol properties. Returns true when the property was consumed.
pub fn apply(s: &mut Style, name: &str, value: &str, lctx: &LenCtx) -> bool {
    let n = name.strip_prefix("-webkit-").unwrap_or(name);
    let known = matches!(
        n,
        "columns" | "column-count" | "column-width" | "column-gap" | "column-rule" | "column-rule-width" | "column-rule-style"
            | "column-rule-color" | "column-fill" | "column-span" | "break-inside" | "break-before" | "break-after"
            | "page-break-inside" | "page-break-before" | "page-break-after" | "orphans" | "widows" | "gap" | "grid-gap"
    );
    if !known {
        return false;
    }
    let v = value.trim().to_ascii_lowercase();
    let cur = s.color;
    let mut consumed = true;
    let slot = s.mcol.get_or_insert_with(|| Rc::new(McolStyle::default()));
    let m = Rc::make_mut(slot);
    match n {
        "columns" => {
            m.count = None;
            m.width = None;
            for t in v.split_whitespace() {
                if t == "auto" {
                    continue;
                }
                if let Some(c) = parse_count(t) {
                    m.count = Some(c);
                } else if let Some(w) = px(parse_len(t, lctx)) {
                    m.width = Some(w);
                }
            }
        }
        "column-count" => m.count = if v == "auto" { None } else { parse_count(&v) },
        "column-width" => m.width = if v == "auto" { None } else { px(parse_len(&v, lctx)) },
        "column-gap" => {
            consumed = false; // flex and grid have it too
            m.gap = if v == "normal" { None } else { px(parse_len(&v, lctx)) };
        }
        "gap" | "grid-gap" => {
            // `gap: <row> <column>?`: only the column part matters here; the normal handler still runs.
            consumed = false;
            let parts: Vec<&str> = v.split_whitespace().collect();
            if let Some(t) = parts.get(1).or(parts.first()) {
                m.gap = if *t == "normal" { None } else { px(parse_len(t, lctx)) };
            }
        }
        "column-rule" => {
            m.rule_w = 3.0;
            m.rule_style = BorderStyle::None;
            m.rule_color = None;
            for t in split_top(&v, ' ').into_iter().map(str::trim).filter(|t| !t.is_empty()) {
                if let Some(st) = parse_style(t) {
                    m.rule_style = st;
                } else if let Some(w) = parse_rule_width(t, lctx) {
                    m.rule_w = w;
                } else if let Some(c) = parse_color(t, cur) {
                    m.rule_color = Some(c);
                }
            }
        }
        "column-rule-width" => {
            if let Some(w) = parse_rule_width(&v, lctx) {
                m.rule_w = w;
            }
        }
        "column-rule-style" => {
            if let Some(st) = parse_style(&v) {
                m.rule_style = st;
            }
        }
        "column-rule-color" => m.rule_color = parse_color(&v, cur),
        "column-fill" => m.fill_auto = v == "auto",
        "column-span" => m.span_all = v == "all",
        "break-inside" | "page-break-inside" => m.avoid_inside = matches!(v.as_str(), "avoid" | "avoid-column" | "avoid-page"),
        "break-before" | "page-break-before" => m.before = brk(&v),
        "break-after" | "page-break-after" => m.after = brk(&v),
        "orphans" => m.orphans = parse_count(&v),
        "widows" => m.widows = parse_count(&v),
        _ => {}
    }
    consumed
}

// ---------------------------------------------------------------------------------------------
// Box construction
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Participates in the column flow.
    Flow,
    /// `column-span: all`.
    Span,
    /// Out of flow (absolutely positioned): stays a direct child of the container.
    Pass,
}

pub fn kind_of(s: &Style) -> Kind {
    if s.position == Position::Absolute {
        Kind::Pass
    } else if s.mcol.as_ref().is_some_and(|m| m.span_all) {
        Kind::Span
    } else {
        Kind::Flow
    }
}

#[derive(Clone, Debug)]
struct Seg {
    kind: Kind,
    /// Sizer (flow segments) or the box itself.
    z: usize,
    /// Flow box (flow segments only).
    f: usize,
}

struct Res {
    cw: f32,
    gap: f32,
    starts: Vec<f32>,
    zh: f32,
}

struct Plan {
    container: usize,
    style: Rc<Style>,
    segs: Vec<Seg>,
    res: Vec<Option<Res>>,
}

thread_local! {
    static PLANS: RefCell<Vec<Plan>> = const { RefCell::new(Vec::new()) };
}

/// Forgets plans from an earlier render.
pub fn reset() {
    PLANS.with(|p| p.borrow_mut().clear());
}

/// Wraps the children of a column container. `mk(style, children, tag)` creates a container box.
/// Returns the new children of the container and the indexes of the created sizer/flow boxes.
/// Call `bind` with the container's index right after it is created.
pub fn wrap(style: &Rc<Style>, kids: Vec<usize>, kinds: &[Kind], mk: &mut dyn FnMut(Rc<Style>, Vec<usize>, &str) -> usize) -> (Vec<usize>, Vec<usize>) {
    let mut out = vec![];
    let mut created = vec![];
    let mut segs = vec![];
    let mut run: Vec<usize> = vec![];
    let plain = |shrink: f32| {
        let mut st = Style::default();
        st.flex_shrink = shrink;
        Rc::new(st)
    };
    let flush = |run: &mut Vec<usize>, out: &mut Vec<usize>, segs: &mut Vec<Seg>, created: &mut Vec<usize>, mk: &mut dyn FnMut(Rc<Style>, Vec<usize>, &str) -> usize| {
        if run.is_empty() {
            return;
        }
        let f = mk(plain(0.0), std::mem::take(run), "#mc-flow");
        let z = mk(plain(0.0), vec![f], "#mc-sizer");
        out.push(z);
        created.push(f);
        created.push(z);
        segs.push(Seg { kind: Kind::Flow, z, f });
    };
    for (i, &k) in kids.iter().enumerate() {
        match kinds[i] {
            Kind::Flow => run.push(k),
            other => {
                flush(&mut run, &mut out, &mut segs, &mut created, mk);
                out.push(k);
                segs.push(Seg { kind: other, z: k, f: k });
            }
        }
    }
    flush(&mut run, &mut out, &mut segs, &mut created, mk);
    let n = segs.len();
    PLANS.with(|p| p.borrow_mut().push(Plan { container: usize::MAX, style: style.clone(), segs, res: (0..n).map(|_| None).collect() }));
    (out, created)
}

/// Records the index of the container whose children were just wrapped.
pub fn bind(container: usize) {
    PLANS.with(|p| {
        if let Some(pl) = p.borrow_mut().last_mut() {
            pl.container = container;
        }
    });
}

// ---------------------------------------------------------------------------------------------
// Layout passes
// ---------------------------------------------------------------------------------------------

/// Gives the passes access to the host layout (default mode or standards mode).
pub trait Host {
    fn boxes(&mut self) -> &mut Vec<LBox>;
    fn patch(&mut self, idx: usize, f: &mut dyn FnMut(&mut taffy::Style));
    /// Lays the whole tree out again and refreshes the box geometry.
    fn run(&mut self);
}

/// Used column count and width for available width `w` (CSS Multi-column Level 1, 3.4).
pub fn used_geometry(m: &McolStyle, w: f32, gap: f32) -> (u32, f32) {
    let w = w.max(0.0);
    let n = match (m.count, m.width) {
        (Some(c), None) => c,
        (None, Some(cw)) => (((w + gap) / (cw.max(1.0) + gap)).floor() as i64).max(1) as u32,
        (Some(c), Some(cw)) => c.min((((w + gap) / (cw.max(1.0) + gap)).floor() as i64).max(1) as u32),
        (None, None) => 1,
    };
    let n = n.max(1);
    let cw = ((w - gap * (n - 1) as f32) / n as f32).max(0.0);
    (n, cw)
}

struct Geo {
    n: u32,
    cw: f32,
    gap: f32,
}

fn geometry(pl: &Plan, boxes: &[LBox]) -> Option<Geo> {
    let m = pl.style.mcol.as_ref()?;
    let first = pl.segs.iter().find(|s| s.kind == Kind::Flow)?;
    let w = boxes[first.z].w;
    let gap = m.gap.unwrap_or(pl.style.font_size);
    let (n, cw) = used_geometry(m, w, gap);
    Some(Geo { n, cw, gap })
}

pub fn layout_passes(h: &mut dyn Host) {
    let plans = PLANS.with(|p| std::mem::take(&mut *p.borrow_mut()));
    let mut plans = plans;
    if plans.iter().all(|p| p.container == usize::MAX) {
        PLANS.with(|p| *p.borrow_mut() = plans);
        return;
    }
    // 1. fix the flow widths (twice, so nested containers see their final width)
    for _ in 0..2 {
        let mut changed = false;
        for pl in plans.iter() {
            let Some(g) = geometry(pl, h.boxes()) else { continue };
            for s in pl.segs.iter().filter(|s| s.kind == Kind::Flow) {
                let fw = g.cw.ceil(); // Taffy rounds box sizes to whole pixels: measure and line layout must agree (ceil keeps every Chrome line)
                if (h.boxes()[s.f].w - fw).abs() > 0.01 || h.boxes()[s.f].style.width != Len::Px(fw) {
                    let mut st = (*h.boxes()[s.f].style).clone();
                    st.width = Len::Px(fw);
                    h.boxes()[s.f].style = Rc::new(st);
                    h.patch(s.f, &mut |t| t.size.width = taffy::Dimension::length(fw));
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
        h.run();
    }
    // 2. column breaks and heights, inner containers first; those that are not inside one another settle together
    let depth = nesting(h.boxes(), &plans);
    for level in (0..=depth.iter().copied().max().unwrap_or(0)).rev() {
        let mut any = false;
        for pi in (0..plans.len()).filter(|&i| depth[i] == level) {
            let Some(g) = geometry(&plans[pi], h.boxes()) else { continue };
            let m = plans[pi].style.mcol.clone().unwrap_or_default();
            let nflow = plans[pi].segs.iter().filter(|s| s.kind == Kind::Flow).count();
            let cont = &h.boxes()[plans[pi].container];
            let avail = match (plans[pi].style.height, nflow) {
                (Len::Px(_), 1) => Some((cont.h - cont.border[0] - cont.border[2] - cont.padding[0] - cont.padding[2]).max(0.0)),
                _ => None,
            };
            for si in 0..plans[pi].segs.len() {
                let seg = plans[pi].segs[si].clone();
                if seg.kind != Kind::Flow {
                    continue;
                }
                let total = h.boxes()[seg.f].h;
                let (starts, zh) = fragment(h.boxes(), seg.f, total, g.n, m.fill_auto, avail);
                h.patch(seg.z, &mut |t| t.size.height = taffy::Dimension::length(zh));
                plans[pi].res[si] = Some(Res { cw: g.cw, gap: g.gap, starts, zh });
                any = true;
            }
        }
        if any {
            h.run();
        }
    }
    PLANS.with(|p| *p.borrow_mut() = plans);
}

/// For every plan, how many column containers its container is in.
fn nesting(boxes: &[LBox], plans: &[Plan]) -> Vec<usize> {
    let mut parent = vec![usize::MAX; boxes.len()];
    for (i, b) in boxes.iter().enumerate() {
        for &c in &b.children {
            if let Some(p) = parent.get_mut(c) {
                *p = i;
            }
        }
    }
    let containers: std::collections::HashSet<usize> = plans.iter().map(|p| p.container).collect();
    let around = |mut i: usize| {
        let mut n = 0;
        while let Some(&p) = parent.get(i).filter(|&&p| p != usize::MAX) {
            n += containers.contains(&p) as usize;
            i = p;
        }
        n
    };
    plans.iter().map(|p| around(p.container)).collect()
}

// ---------------------------------------------------------------------------------------------
// Break finding
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
struct Cand {
    /// Flow coordinate where the next column starts.
    top: f32,
    /// End of the content that stays in the previous column.
    bottom: f32,
    forced: bool,
    /// Violates orphans/widows.
    weak: bool,
}

const EPS: f32 = 0.5;

struct Walk<'a> {
    boxes: &'a [LBox],
    hc: f32,
    out: Vec<Cand>,
}

fn splittable(b: &LBox) -> bool {
    use crate::style::Display;
    matches!(b.kind, BoxKind::Container)
        && !b.children.is_empty()
        && !matches!(b.style.display, Display::Flex | Display::Grid)
        && !b.style.overflow_hidden
        && b.style.flex_direction.is_none()
        && !matches!(b.tag.as_str(), "table" | "tr" | "td" | "th" | "tbody" | "thead" | "tfoot")
}

impl Walk<'_> {
    fn children(&mut self, parent: usize, oy: f32, orph: u32, wid: u32) {
        let mut kids: Vec<usize> = self.boxes[parent].children.iter().copied().filter(|&c| !matches!(self.boxes[c].style.position, Position::Absolute)).collect();
        kids.sort_by(|&a, &b| self.boxes[a].y.partial_cmp(&self.boxes[b].y).unwrap_or(std::cmp::Ordering::Equal));
        for (j, &c) in kids.iter().enumerate() {
            let b = &self.boxes[c];
            let top = oy + b.y;
            if j > 0 {
                let p = &self.boxes[kids[j - 1]];
                let pb = oy + p.y + p.h;
                if top >= pb - 0.5 {
                    let (bm, pm) = (b.style.mcol.as_deref(), p.style.mcol.as_deref());
                    let forced = bm.is_some_and(|m| m.before == Brk::Column) || pm.is_some_and(|m| m.after == Brk::Column);
                    let avoid = bm.is_some_and(|m| m.before == Brk::Avoid) || pm.is_some_and(|m| m.after == Brk::Avoid);
                    if forced || !avoid {
                        self.out.push(Cand { top, bottom: pb, forced, weak: false });
                    }
                }
            }
            self.node(c, top, orph, wid);
        }
    }

    fn node(&mut self, i: usize, top: f32, orph: u32, wid: u32) {
        let b = &self.boxes[i];
        let m = b.style.mcol.as_deref();
        if m.is_some_and(|m| m.avoid_inside) && b.h <= self.hc + EPS {
            return;
        }
        let orph = m.and_then(|m| m.orphans).unwrap_or(orph);
        let wid = m.and_then(|m| m.widows).unwrap_or(wid);
        match &b.kind {
            BoxKind::Text(_) | BoxKind::Lines(_) => {
                // lines as (start, end) in the box's own coordinates
                let mut lines: Vec<(f32, f32)> = vec![];
                if !b.children.is_empty() {
                    // line boxes: the pieces are child boxes
                    let mut iv: Vec<(f32, f32, f32)> = vec![];
                    pieces(self.boxes, i, 0.0, &mut iv);
                    iv.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
                    for (s, e, h) in iv {
                        match lines.last_mut() {
                            Some(l) if s < l.1 - 0.35 * h.max(1.0) => l.1 = l.1.max(e),
                            _ => lines.push((s, e)),
                        }
                    }
                } else if let BoxKind::Text(tb) = &b.kind {
                    let off = b.border[0] + b.padding[0];
                    for l in tb.lines() {
                        lines.push((off + l.top, off + l.top + l.height));
                    }
                }
                let m = lines.len() as u32;
                for j in 1..lines.len() {
                    let weak = !((j as u32) >= orph && m - j as u32 >= wid);
                    self.out.push(Cand { top: top + lines[j].0, bottom: top + lines[j - 1].1, forced: false, weak });
                }
            }
            BoxKind::Container if splittable(b) => self.children(i, top, orph, wid),
            _ => {}
        }
    }
}

/// (top, bottom, height) of the pieces in the lines of box `i`. A group is not a piece itself: it may span several lines.
fn pieces(boxes: &[LBox], i: usize, dy: f32, out: &mut Vec<(f32, f32, f32)>) {
    for &c in &boxes[i].children {
        let b = &boxes[c];
        if b.tag == "#group" {
            pieces(boxes, c, dy + b.y, out);
        } else {
            out.push((dy + b.y, dy + b.y + b.h, b.h));
        }
    }
}

fn candidates(boxes: &[LBox], f: usize, hc: f32) -> Vec<Cand> {
    let mut w = Walk { boxes, hc, out: vec![] };
    w.children(f, 0.0, 2, 2);
    let mut v = w.out;
    v.sort_by(|a, b| a.top.partial_cmp(&b.top).unwrap_or(std::cmp::Ordering::Equal));
    v
}

/// Greedy column filling: returns the start of every column and the end of its content.
fn breaks(c: &[Cand], total: f32, hc: f32) -> (Vec<f32>, Vec<f32>) {
    let mut starts = vec![0.0f32];
    let mut ends = vec![];
    loop {
        let s = *starts.last().unwrap_or(&0.0);
        let after: Vec<&Cand> = c.iter().filter(|x| x.top > s + 0.5).collect();
        let forced = after.iter().find(|x| x.forced).copied();
        if total - s <= hc + EPS && forced.is_none() {
            ends.push(total);
            break;
        }
        let fits = |x: &&&Cand| x.bottom - s <= hc + EPS;
        let mut pick = after.iter().filter(fits).filter(|x| !x.weak || x.forced).last().copied().copied();
        if let (Some(p), Some(f)) = (pick, forced) {
            if p.top > f.top {
                pick = Some(*f);
            }
        }
        if pick.is_none() {
            pick = after.iter().filter(fits).last().copied().copied();
        }
        if pick.is_none() {
            // nothing fits: overflow up to the next possible break
            pick = after.first().copied().copied();
            if let (Some(p), Some(f)) = (pick, forced) {
                if p.top > f.top {
                    pick = Some(*f);
                }
            }
        }
        match pick {
            Some(p) => {
                ends.push(p.bottom);
                starts.push(p.top);
            }
            None => {
                ends.push(total);
                break;
            }
        }
    }
    (starts, ends)
}

/// Column starts and the column height for one flow.
fn fragment(boxes: &[LBox], f: usize, total: f32, n: u32, fill_auto: bool, avail: Option<f32>) -> (Vec<f32>, f32) {
    if total <= 0.0 {
        return (vec![0.0], avail.unwrap_or(0.0));
    }
    let used = |starts: &[f32], ends: &[f32]| starts.iter().zip(ends).map(|(s, e)| e - s).fold(0.0f32, f32::max);
    if fill_auto {
        let hc = avail.unwrap_or(total);
        let (s, e) = breaks(&candidates(boxes, f, hc), total, hc);
        let u = avail.unwrap_or_else(|| used(&s, &e));
        return (s, u);
    }
    // balance: smallest height that fits into n columns
    let count = |hc: f32| breaks(&candidates(boxes, f, hc), total, hc).0.len() as u32;
    let (mut lo, mut hi) = (total / n as f32, total);
    if count(hi) > n {
        // forced breaks need more columns than available: keep the natural result
        let (s, e) = breaks(&candidates(boxes, f, hi), total, hi);
        let u = avail.unwrap_or_else(|| used(&s, &e));
        return (s, u);
    }
    for _ in 0..24 {
        if hi - lo < 1.0 / 64.0 {
            break;
        }
        let mid = (lo + hi) / 2.0;
        if count(mid) <= n {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    let (s, e) = breaks(&candidates(boxes, f, hi), total, hi);
    let bal = used(&s, &e);
    match avail {
        Some(a) if bal > a + EPS => {
            let (s, _) = breaks(&candidates(boxes, f, a), total, a);
            (s, a)
        }
        Some(a) => (s, a),
        None => (s, bal),
    }
}

// ---------------------------------------------------------------------------------------------
// Slicing
// ---------------------------------------------------------------------------------------------

fn clone_band(boxes: &mut Vec<LBox>, i: usize, lo: f32, hi: f32) -> usize {
    let kids = boxes[i].children.clone();
    let mut nk = vec![];
    for c in kids {
        let (cy, ch, tf) = {
            let cb = &boxes[c];
            (cb.y, cb.h, !cb.style.transform.is_empty())
        };
        let inside = if ch <= 0.0 { cy >= lo && cy < hi } else { cy < hi && cy + ch > lo };
        if inside || tf {
            nk.push(clone_band(boxes, c, lo - cy, hi - cy));
        }
    }
    let b = &boxes[i];
    let kind = match &b.kind {
        BoxKind::Container => BoxKind::Container,
        BoxKind::Text(t) => BoxKind::Text(t.clone()),
        BoxKind::Lines(t) => BoxKind::Lines(t.clone()),
        BoxKind::Image(d) => BoxKind::Image(d.clone()),
        BoxKind::Svg(s) => BoxKind::Svg(s.clone()),
    };
    let nb = LBox { style: b.style.clone(), kind, children: nk, tag: b.tag.clone(), node: b.node, x: b.x, y: b.y, w: b.w, h: b.h, exact_w: b.exact_w, border: b.border, padding: b.padding };
    boxes.push(nb);
    boxes.len() - 1
}

fn new_box(boxes: &mut Vec<LBox>, style: Style, tag: &str, x: f32, y: f32, w: f32, h: f32, children: Vec<usize>, border: [f32; 4]) -> usize {
    let node = boxes.first().map(|b| b.node).unwrap_or_else(|| taffy::NodeId::new(0));
    boxes.push(LBox { style: Rc::new(style), kind: BoxKind::Container, children, tag: tag.to_string(), node, x, y, w, h, exact_w: w, border, padding: [0.0; 4] });
    boxes.len() - 1
}

/// Replaces every flow by its columns. Call after the last layout pass (and after list markers exist).
pub fn slice_all(boxes: &mut Vec<LBox>) {
    let plans = PLANS.with(|p| std::mem::take(&mut *p.borrow_mut()));
    for pl in plans.iter() {
        let m = pl.style.mcol.clone().unwrap_or_default();
        for (si, seg) in pl.segs.iter().enumerate() {
            let Some(r) = &pl.res[si] else { continue };
            if seg.kind != Kind::Flow {
                continue;
            }
            let fh = boxes[seg.f].h;
            let ex = 4096.0f32; // wide: only the vertical band clips (list markers and shadows may stick out sideways)
            let mut cols = vec![];
            for (k, &lo) in r.starts.iter().enumerate() {
                let last = k + 1 == r.starts.len();
                let hi = if last { lo + r.zh.max(fh - lo).max(0.0) } else { r.starts[k + 1] };
                let copy = clone_band(boxes, seg.f, lo, hi);
                boxes[copy].x = ex;
                boxes[copy].y = -lo;
                boxes[copy].w = r.cw;
                let mut st = Style::default();
                st.overflow_hidden = true;
                let x = k as f32 * (r.cw + r.gap) - ex;
                cols.push(new_box(boxes, st, "#mc-col", x, 0.0, r.cw + 2.0 * ex, hi - lo, vec![copy], [0.0; 4]));
            }
            if m.rule_style != BorderStyle::None && m.rule_w > 0.0 {
                let color = m.rule_color.unwrap_or(pl.style.color);
                for k in 1..r.starts.len() {
                    let mut st = Style::default();
                    st.border_width = [0.0, 0.0, 0.0, m.rule_w];
                    st.border_style = [BorderStyle::None, BorderStyle::None, BorderStyle::None, m.rule_style];
                    st.border_color = [color; 4];
                    let x = k as f32 * (r.cw + r.gap) - r.gap / 2.0 - m.rule_w / 2.0;
                    cols.push(new_box(boxes, st, "#mc-rule", x, 0.0, m.rule_w, r.zh, vec![], [0.0, 0.0, 0.0, m.rule_w]));
                }
            }
            boxes[seg.z].children = cols;
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Default-mode host
// ---------------------------------------------------------------------------------------------

pub(crate) mod def_host {
    use super::*;
    use taffy::{AvailableSpace, NodeId as TNode, Size, TaffyTree};

    pub struct DefHost<'a> {
        pub boxes: &'a mut Vec<LBox>,
        pub tree: &'a mut TaffyTree<usize>,
        pub eng: &'a mut crate::text::TextEngine,
        pub root: TNode,
        pub avail: Size<AvailableSpace>,
    }

    impl Host for DefHost<'_> {
        fn boxes(&mut self) -> &mut Vec<LBox> {
            self.boxes
        }
        fn patch(&mut self, idx: usize, f: &mut dyn FnMut(&mut taffy::Style)) {
            let node = self.boxes[idx].node;
            if let Ok(st) = self.tree.style(node) {
                let mut st = st.clone();
                f(&mut st);
                let _ = self.tree.set_style(node, st);
            }
        }
        fn run(&mut self) {
            let boxes = &mut *self.boxes;
            let eng = &mut *self.eng;
            self.tree
                .compute_layout_with_measure(self.root, self.avail, |inputs, _node, ctx, style| {
                    taffy::compute_leaf_layout(
                        inputs,
                        style,
                        |_, _| 0.0,
                        |known, avail| match ctx {
                            Some(idx) => crate::layout::measure_box_pub(&mut boxes[*idx], eng, known, avail),
                            None => Size::ZERO,
                        },
                    )
                })
                .expect("layout");
            for b in boxes.iter_mut() {
                if let Ok(l) = self.tree.layout(b.node) {
                    let l = *l;
                    b.x = l.location.x;
                    b.y = l.location.y;
                    b.w = l.size.width;
                    b.h = l.size.height;
                    b.border = [l.border.top, l.border.right, l.border.bottom, l.border.left];
                    b.padding = [l.padding.top, l.padding.right, l.padding.bottom, l.padding.left];
                }
            }
        }
    }
}

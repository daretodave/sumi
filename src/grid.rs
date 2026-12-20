//! CSS Grid: parsing of the grid properties into Taffy's grid style types.
//!
//! The parsed values live in `Style::grid` (None for documents that never use grid) and are
//! copied onto the Taffy style by `to_taffy_hook` when the box is created.

use crate::css::{LenCtx, Len, parse_len, parse_number};
use crate::style::{Display, Style};
use std::rc::Rc;
use taffy::{
    AlignContent, AlignItems, AlignSelf, GridAutoFlow, GridPlacement, GridTemplateArea, GridTemplateAreas,
    GridTemplateComponent, GridTemplateRepetition, Line, MaxTrackSizingFunction,
    MinTrackSizingFunction, RepetitionCount, TrackSizingFunction,
};

type Place = GridPlacement<String>;
type Comp = GridTemplateComponent<String>;

#[derive(Clone, Debug)]
pub struct GridStyle {
    pub cols: Vec<Comp>,
    pub rows: Vec<Comp>,
    pub col_names: Vec<Vec<String>>,
    pub row_names: Vec<Vec<String>>,
    pub auto_cols: Vec<TrackSizingFunction>,
    pub auto_rows: Vec<TrackSizingFunction>,
    pub auto_flow: GridAutoFlow,
    pub areas: Option<GridTemplateAreas<String>>,
    pub row: Line<Place>,
    pub col: Line<Place>,
    pub justify_items: Option<AlignItems>,
    pub justify_self: Option<AlignSelf>,
}

impl Default for GridStyle {
    fn default() -> Self {
        GridStyle {
            cols: vec![],
            rows: vec![],
            col_names: vec![],
            row_names: vec![],
            auto_cols: vec![],
            auto_rows: vec![],
            auto_flow: GridAutoFlow::Row,
            areas: None,
            row: Line { start: Place::Auto, end: Place::Auto },
            col: Line { start: Place::Auto, end: Place::Auto },
            justify_items: None,
            justify_self: None,
        }
    }
}

/// Copies the grid style onto the Taffy style (called from `layout::to_taffy`).
pub fn to_taffy_hook(s: &Style, t: &mut taffy::Style) {
    let is_grid = s.display == Display::Grid;
    if is_grid {
        t.display = taffy::Display::Grid;
    }
    let Some(g) = &s.grid else { return };
    if is_grid {
        t.grid_template_columns = g.cols.clone().into();
        t.grid_template_rows = g.rows.clone().into();
        t.grid_template_column_names = g.col_names.iter().map(|v| v.clone().into()).collect();
        t.grid_template_row_names = g.row_names.iter().map(|v| v.clone().into()).collect();
        t.grid_auto_columns = g.auto_cols.clone().into();
        t.grid_auto_rows = g.auto_rows.clone().into();
        t.grid_auto_flow = g.auto_flow;
        t.grid_template_areas = g.areas.clone();
        if let Some(j) = g.justify_items {
            t.justify_items = j;
        }
    }
    t.grid_row = g.row.clone();
    t.grid_column = g.col.clone();
    if let Some(j) = g.justify_self {
        t.justify_self = Some(j);
    }
}

// ---------------------------------------------------------------------------------------------
// Tokenizing
// ---------------------------------------------------------------------------------------------

/// Splits on whitespace at paren/bracket/quote depth zero. Quoted strings stay one token (with quotes).
fn tokens(s: &str) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    for ch in s.chars() {
        if let Some(q) = quote {
            cur.push(ch);
            if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => {
                if depth == 0 && !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
                quote = Some(ch);
                cur.push(ch);
            }
            '(' | '[' => {
                depth += 1;
                cur.push(ch);
            }
            ')' | ']' => {
                depth -= 1;
                cur.push(ch);
                if depth == 0 && ch == ']' {
                    out.push(std::mem::take(&mut cur));
                }
            }
            c if c.is_whitespace() && depth <= 0 => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Splits `s` at the first top-level occurrence of `sep` (outside parens/quotes).
fn split_once_top(s: &str, sep: char) -> (&str, Option<&str>) {
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    for (i, ch) in s.char_indices() {
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            c if c == sep && depth == 0 => return (&s[..i], Some(&s[i + 1..])),
            _ => {}
        }
    }
    (s, None)
}

// ---------------------------------------------------------------------------------------------
// Tracks
// ---------------------------------------------------------------------------------------------

fn parse_min(tok: &str, lctx: &LenCtx) -> Option<MinTrackSizingFunction> {
    let t = tok.trim().to_ascii_lowercase();
    Some(match t.as_str() {
        "auto" => MinTrackSizingFunction::auto(),
        "min-content" => MinTrackSizingFunction::min_content(),
        "max-content" => MinTrackSizingFunction::max_content(),
        _ => match parse_len(&t, lctx)? {
            Len::Px(p) => MinTrackSizingFunction::length(p),
            Len::Pct(p) => MinTrackSizingFunction::percent(p / 100.0),
            Len::Auto => MinTrackSizingFunction::auto(),
        },
    })
}

fn parse_max(tok: &str, lctx: &LenCtx) -> Option<MaxTrackSizingFunction> {
    let t = tok.trim().to_ascii_lowercase();
    Some(match t.as_str() {
        "auto" => MaxTrackSizingFunction::auto(),
        "min-content" => MaxTrackSizingFunction::min_content(),
        "max-content" => MaxTrackSizingFunction::max_content(),
        _ => {
            if let Some(n) = t.strip_suffix("fr") {
                return parse_number(n).filter(|n| *n >= 0.0).map(MaxTrackSizingFunction::fr);
            }
            if let Some(arg) = t.strip_prefix("fit-content(").and_then(|r| r.strip_suffix(')')) {
                return match parse_len(arg, lctx)? {
                    Len::Px(p) => Some(MaxTrackSizingFunction::fit_content_px(p)),
                    Len::Pct(p) => Some(MaxTrackSizingFunction::fit_content_percent(p / 100.0)),
                    Len::Auto => None,
                };
            }
            match parse_len(&t, lctx)? {
                Len::Px(p) => MaxTrackSizingFunction::length(p),
                Len::Pct(p) => MaxTrackSizingFunction::percent(p / 100.0),
                Len::Auto => MaxTrackSizingFunction::auto(),
            }
        }
    })
}

fn parse_track(tok: &str, lctx: &LenCtx) -> Option<TrackSizingFunction> {
    let t = tok.trim().to_ascii_lowercase();
    if let Some(args) = t.strip_prefix("minmax(").and_then(|r| r.strip_suffix(')')) {
        let (a, b) = split_once_top(args, ',');
        let min = parse_min(a, lctx)?;
        let max = parse_max(b?, lctx)?;
        return Some(TrackSizingFunction { min, max });
    }
    if t.starts_with("fit-content(") {
        let max = parse_max(&t, lctx)?;
        return Some(TrackSizingFunction { min: MinTrackSizingFunction::auto(), max });
    }
    let max = parse_max(&t, lctx)?;
    // A flexible track is `minmax(auto, <fr>)`; everything else uses the same min and max.
    let min = if t.ends_with("fr") { MinTrackSizingFunction::auto() } else { parse_min(&t, lctx)? };
    Some(TrackSizingFunction { min, max })
}

fn parse_names(tok: &str) -> Option<Vec<String>> {
    let inner = tok.strip_prefix('[')?.strip_suffix(']')?;
    Some(inner.split_whitespace().map(|s| s.to_string()).collect())
}

/// Parses a track list. Returns (components, line names per line) where the names vector is
/// empty when no line names were used.
fn parse_template(v: &str, lctx: &LenCtx) -> Option<(Vec<Comp>, Vec<Vec<String>>)> {
    let toks = tokens(v);
    if toks.len() == 1 && toks[0].eq_ignore_ascii_case("none") {
        return Some((vec![], vec![]));
    }
    let mut comps: Vec<Comp> = vec![];
    let mut names: Vec<Vec<String>> = vec![];
    let mut pending: Vec<String> = vec![];
    for t in &toks {
        if t.starts_with('[') {
            pending.extend(parse_names(t)?);
            continue;
        }
        let lower = t.to_ascii_lowercase();
        if let Some(args) = lower.strip_prefix("repeat(").and_then(|r| r.strip_suffix(')')) {
            let (cnt, rest) = split_once_top(args, ',');
            let rest = rest?;
            let count = match cnt.trim() {
                "auto-fill" => RepetitionCount::AutoFill,
                "auto-fit" => RepetitionCount::AutoFit,
                n => RepetitionCount::Count(n.parse::<u16>().ok().filter(|n| *n > 0)?),
            };
            // Re-read the original-case names from the untouched token.
            let rest_orig = &t[t.find(',')? + 1..t.len() - 1];
            let _ = rest;
            let mut tracks = vec![];
            let mut line_names: Vec<Vec<String>> = vec![];
            let mut p: Vec<String> = vec![];
            for rt in tokens(rest_orig) {
                if rt.starts_with('[') {
                    p.extend(parse_names(&rt)?);
                } else {
                    tracks.push(parse_track(&rt, lctx)?);
                    line_names.push(std::mem::take(&mut p));
                }
            }
            line_names.push(p);
            if tracks.is_empty() {
                return None;
            }
            if line_names.iter().all(|n| n.is_empty()) {
                line_names.clear();
            }
            comps.push(GridTemplateComponent::Repeat(GridTemplateRepetition { count, tracks, line_names }));
        } else {
            comps.push(GridTemplateComponent::Single(parse_track(t, lctx)?));
        }
        names.push(std::mem::take(&mut pending));
    }
    names.push(pending);
    if names.iter().all(|n| n.is_empty()) {
        names.clear();
    }
    Some((comps, names))
}

fn parse_auto_tracks(v: &str, lctx: &LenCtx) -> Option<Vec<TrackSizingFunction>> {
    let toks = tokens(v);
    if toks.len() == 1 && toks[0].eq_ignore_ascii_case("auto") {
        return Some(vec![]);
    }
    toks.iter().map(|t| parse_track(t, lctx)).collect()
}

// ---------------------------------------------------------------------------------------------
// Areas
// ---------------------------------------------------------------------------------------------

fn build_areas(rows: &[String]) -> Option<GridTemplateAreas<String>> {
    let cells: Vec<Vec<&str>> = rows.iter().map(|r| r.split_whitespace().collect()).collect();
    let ncols = cells.first()?.len();
    if ncols == 0 || cells.iter().any(|r| r.len() != ncols) {
        return None;
    }
    let mut areas: Vec<GridTemplateArea<String>> = vec![];
    for (ri, row) in cells.iter().enumerate() {
        for (ci, name) in row.iter().enumerate() {
            if name.chars().all(|c| c == '.') {
                continue;
            }
            let (r, c) = (ri as u16 + 1, ci as u16 + 1);
            if let Some(a) = areas.iter_mut().find(|a| a.name == *name) {
                a.row_start = a.row_start.min(r);
                a.column_start = a.column_start.min(c);
                a.row_end = a.row_end.max(r + 1);
                a.column_end = a.column_end.max(c + 1);
            } else {
                areas.push(GridTemplateArea {
                    name: name.to_string(),
                    row_start: r,
                    row_end: r + 1,
                    column_start: c,
                    column_end: c + 1,
                });
            }
        }
    }
    Some(GridTemplateAreas { areas: areas.into(), row_count: cells.len() as u16, column_count: ncols as u16 })
}

fn unquote(t: &str) -> &str {
    t.trim_matches(|c| c == '"' || c == '\'')
}

fn parse_areas(v: &str) -> Option<Option<GridTemplateAreas<String>>> {
    let toks = tokens(v);
    if toks.len() == 1 && toks[0].eq_ignore_ascii_case("none") {
        return Some(None);
    }
    let rows: Vec<String> = toks.iter().filter(|t| t.starts_with('"') || t.starts_with('\'')).map(|t| unquote(t).to_string()).collect();
    if rows.is_empty() || rows.len() != toks.len() {
        return None;
    }
    build_areas(&rows).map(Some)
}

// ---------------------------------------------------------------------------------------------
// Placement
// ---------------------------------------------------------------------------------------------

fn is_ident(t: &str) -> bool {
    t.chars().next().is_some_and(|c| c.is_alphabetic() || c == '_' || c == '-' || !c.is_ascii())
        && !t.eq_ignore_ascii_case("auto")
        && !t.eq_ignore_ascii_case("span")
}

fn parse_place(v: &str) -> Option<Place> {
    let toks: Vec<&str> = v.split_whitespace().collect();
    match toks.as_slice() {
        [a] if a.eq_ignore_ascii_case("auto") => Some(Place::Auto),
        [a] => {
            if let Ok(n) = a.parse::<i16>() {
                (n != 0).then(|| <Place as taffy::style_helpers::TaffyGridLine>::from_line_index(n))
            } else if is_ident(a) {
                Some(Place::NamedLine(a.to_string(), 0))
            } else {
                None
            }
        }
        [s, x] if s.eq_ignore_ascii_case("span") => {
            if let Ok(n) = x.parse::<u16>() {
                (n > 0).then_some(Place::Span(n))
            } else if is_ident(x) {
                Some(Place::NamedSpan(x.to_string(), 1))
            } else {
                None
            }
        }
        [x, s] if s.eq_ignore_ascii_case("span") && x.parse::<u16>().is_ok() => Some(Place::Span(x.parse().ok()?)),
        [n, name] if n.parse::<i16>().is_ok() && is_ident(name) => Some(Place::NamedLine(name.to_string(), n.parse().ok()?)),
        [s, n, name] if s.eq_ignore_ascii_case("span") && n.parse::<u16>().is_ok() && is_ident(name) => {
            Some(Place::NamedSpan(name.to_string(), n.parse().ok()?))
        }
        _ => None,
    }
}

/// `a / b` for grid-row / grid-column. A lone identifier is used for both ends.
fn parse_line(v: &str) -> Option<Line<Place>> {
    let (a, b) = split_once_top(v, '/');
    let start = parse_place(a)?;
    let end = match b {
        Some(b) => parse_place(b)?,
        None => match &start {
            Place::NamedLine(n, 0) => Place::NamedLine(n.clone(), 0),
            _ => Place::Auto,
        },
    };
    Some(Line { start, end })
}

fn parse_area(v: &str, g: &mut GridStyle) -> Option<()> {
    let parts: Vec<Place> = v.split('/').map(parse_place).collect::<Option<_>>()?;
    if parts.is_empty() || parts.len() > 4 {
        return None;
    }
    let dup = |p: &Place| if let Place::NamedLine(n, 0) = p { Place::NamedLine(n.clone(), 0) } else { Place::Auto };
    let rs = parts[0].clone();
    let cs = parts.get(1).cloned().unwrap_or_else(|| dup(&rs));
    let re = parts.get(2).cloned().unwrap_or_else(|| dup(&rs));
    let ce = parts.get(3).cloned().unwrap_or_else(|| dup(&cs));
    g.row = Line { start: rs, end: re };
    g.col = Line { start: cs, end: ce };
    Some(())
}

// ---------------------------------------------------------------------------------------------
// Alignment
// ---------------------------------------------------------------------------------------------

fn parse_align(v: &str) -> Option<AlignItems> {
    // Overflow-position keywords (`safe` / `unsafe`) are ignored; the last keyword wins.
    let k = v.split_whitespace().last()?;
    Some(match k {
        "start" | "flex-start" | "self-start" | "left" => AlignItems::START,
        "end" | "flex-end" | "self-end" | "right" => AlignItems::END,
        "center" => AlignItems::CENTER,
        "baseline" => AlignItems::BASELINE,
        "stretch" | "normal" => AlignItems::STRETCH,
        _ => return None,
    })
}

fn parse_content(v: &str) -> Option<AlignContent> {
    Some(match v.split_whitespace().last()? {
        "start" | "flex-start" | "left" => AlignContent::START,
        "end" | "flex-end" | "right" => AlignContent::END,
        "center" => AlignContent::CENTER,
        "stretch" | "normal" => AlignContent::STRETCH,
        "space-between" => AlignContent::SPACE_BETWEEN,
        "space-around" => AlignContent::SPACE_AROUND,
        "space-evenly" => AlignContent::SPACE_EVENLY,
        _ => return None,
    })
}

fn parse_flow(v: &str) -> Option<GridAutoFlow> {
    let mut col = false;
    let mut dense = false;
    for t in v.split_whitespace() {
        match t {
            "row" => col = false,
            "column" => col = true,
            "dense" => dense = true,
            _ => return None,
        }
    }
    Some(match (col, dense) {
        (false, false) => GridAutoFlow::Row,
        (true, false) => GridAutoFlow::Column,
        (false, true) => GridAutoFlow::RowDense,
        (true, true) => GridAutoFlow::ColumnDense,
    })
}

// ---------------------------------------------------------------------------------------------
// Shorthands
// ---------------------------------------------------------------------------------------------

fn set_rows(g: &mut GridStyle, t: (Vec<Comp>, Vec<Vec<String>>)) {
    g.rows = t.0;
    g.row_names = t.1;
}
fn set_cols(g: &mut GridStyle, t: (Vec<Comp>, Vec<Vec<String>>)) {
    g.cols = t.0;
    g.col_names = t.1;
}

/// `grid-template`: `<rows> / <cols>` or the areas form `"a b" 40px "c d" auto / 1fr 2fr`.
fn parse_grid_template(v: &str, g: &mut GridStyle, lctx: &LenCtx) -> Option<()> {
    if v.trim().eq_ignore_ascii_case("none") {
        g.rows.clear();
        g.cols.clear();
        g.areas = None;
        return Some(());
    }
    let (l, r) = split_once_top(v, '/');
    let cols = match r {
        Some(r) => Some(parse_template(r, lctx)?),
        None => None,
    };
    if l.contains('"') || l.contains('\'') {
        let mut area_rows = vec![];
        let mut sizes: Vec<Comp> = vec![];
        let mut pending_row = false;
        for t in tokens(l) {
            if t.starts_with('"') || t.starts_with('\'') {
                if pending_row {
                    sizes.push(GridTemplateComponent::Single(TrackSizingFunction { min: MinTrackSizingFunction::auto(), max: MaxTrackSizingFunction::auto() }));
                }
                area_rows.push(unquote(&t).to_string());
                pending_row = true;
            } else if t.starts_with('[') {
                continue;
            } else if pending_row {
                sizes.push(GridTemplateComponent::Single(parse_track(&t, lctx)?));
                pending_row = false;
            } else {
                return None;
            }
        }
        if pending_row {
            sizes.push(GridTemplateComponent::Single(TrackSizingFunction { min: MinTrackSizingFunction::auto(), max: MaxTrackSizingFunction::auto() }));
        }
        g.areas = Some(build_areas(&area_rows)?);
        set_rows(g, (sizes, vec![]));
    } else {
        set_rows(g, parse_template(l, lctx)?);
        g.areas = None;
    }
    match cols {
        Some(c) => set_cols(g, c),
        None => set_cols(g, (vec![], vec![])),
    }
    Some(())
}

/// `grid`: a template, or `<rows> / auto-flow [dense] <auto-cols>`, or `auto-flow [dense] <auto-rows> / <cols>`.
fn parse_grid(v: &str, g: &mut GridStyle, lctx: &LenCtx) -> Option<()> {
    let lower = v.trim().to_ascii_lowercase();
    let (l, r) = split_once_top(&lower, '/');
    let auto_flow_args = |s: &str| -> Option<(bool, String)> {
        let rest = s.trim().strip_prefix("auto-flow")?;
        let rest = rest.trim();
        match rest.strip_prefix("dense") {
            Some(r) if r.is_empty() || r.starts_with(char::is_whitespace) => Some((true, r.trim().to_string())),
            _ => Some((false, rest.to_string())),
        }
    };
    if let Some(r) = r {
        if let Some((dense, auto)) = auto_flow_args(r) {
            // <rows> / auto-flow [dense] <auto-columns>
            set_rows(g, parse_template(l, lctx)?);
            set_cols(g, (vec![], vec![]));
            g.areas = None;
            g.auto_flow = if dense { GridAutoFlow::ColumnDense } else { GridAutoFlow::Column };
            g.auto_cols = if auto.is_empty() { vec![] } else { parse_auto_tracks(&auto, lctx)? };
            g.auto_rows = vec![];
            return Some(());
        }
        if let Some((dense, auto)) = auto_flow_args(l) {
            set_cols(g, parse_template(r, lctx)?);
            set_rows(g, (vec![], vec![]));
            g.areas = None;
            g.auto_flow = if dense { GridAutoFlow::RowDense } else { GridAutoFlow::Row };
            g.auto_rows = if auto.is_empty() { vec![] } else { parse_auto_tracks(&auto, lctx)? };
            g.auto_cols = vec![];
            return Some(());
        }
    }
    parse_grid_template(v, g, lctx)
}

// ---------------------------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------------------------

/// Handles every grid-related declaration. Returns true when `name` was consumed.
pub fn apply(s: &mut Style, name: &str, value: &str, lctx: &LenCtx) -> bool {
    if !(name.starts_with("grid") || matches!(name, "justify-items" | "justify-self" | "place-items" | "place-self" | "place-content")) {
        return false;
    }
    if name == "grid-gap" {
        return false; // handled by the generic `gap` code
    }
    let v = value.trim();
    let lv = v.to_ascii_lowercase();
    // Work on a copy so an invalid value leaves the style untouched.
    let mut g: GridStyle = s.grid.as_deref().cloned().unwrap_or_default();
    let ok: Option<()> = (|| {
        match name {
            "grid" => parse_grid(v, &mut g, lctx)?,
            "grid-template" => parse_grid_template(v, &mut g, lctx)?,
            "grid-template-columns" => set_cols(&mut g, parse_template(v, lctx)?),
            "grid-template-rows" => set_rows(&mut g, parse_template(v, lctx)?),
            "grid-template-areas" => g.areas = parse_areas(v)?,
            "grid-auto-columns" => g.auto_cols = parse_auto_tracks(v, lctx)?,
            "grid-auto-rows" => g.auto_rows = parse_auto_tracks(v, lctx)?,
            "grid-auto-flow" => g.auto_flow = parse_flow(&lv)?,
            "grid-column" => g.col = parse_line(v)?,
            "grid-row" => g.row = parse_line(v)?,
            "grid-column-start" => g.col.start = parse_place(v)?,
            "grid-column-end" => g.col.end = parse_place(v)?,
            "grid-row-start" => g.row.start = parse_place(v)?,
            "grid-row-end" => g.row.end = parse_place(v)?,
            "grid-area" => parse_area(v, &mut g)?,
            "grid-row-gap" => {
                let l = parse_len(v, lctx).filter(|l| *l != Len::Auto)?;
                s.gap.0 = l;
            }
            "grid-column-gap" => {
                let l = parse_len(v, lctx).filter(|l| *l != Len::Auto)?;
                s.gap.1 = l;
            }
            "justify-items" => g.justify_items = Some(parse_align(&lv)?),
            "justify-self" => g.justify_self = if lv == "auto" { None } else { Some(parse_align(&lv)?) },
            "place-items" => {
                let parts: Vec<&str> = lv.split_whitespace().collect();
                let a = parse_align(parts.first()?)?;
                let j = parse_align(parts.get(1).unwrap_or(&parts[0]))?;
                s.align_items = Some(a);
                s.flex_props_set = true;
                g.justify_items = Some(j);
            }
            "place-self" => {
                let parts: Vec<&str> = lv.split_whitespace().collect();
                let a = if parts[0] == "auto" { None } else { Some(parse_align(parts[0])?) };
                let j = match parts.get(1).copied().unwrap_or(parts[0]) {
                    "auto" => None,
                    p => Some(parse_align(p)?),
                };
                s.align_self = a;
                g.justify_self = j;
            }
            "place-content" => {
                let parts: Vec<&str> = lv.split_whitespace().collect();
                // Two-value form: split by position; keywords like `safe center` are not supported there.
                let (a, j) = if parts.len() >= 2 && !matches!(parts[0], "safe" | "unsafe") {
                    (parse_content(parts[0])?, parse_content(parts[1])?)
                } else {
                    (parse_content(&lv)?, parse_content(&lv)?)
                };
                s.align_content = Some(a);
                s.justify_content = Some(j);
                s.flex_props_set = true;
            }
            _ => return None,
        }
        Some(())
    })();
    if ok.is_some() {
        s.grid = Some(Rc::new(g));
    }
    true
}

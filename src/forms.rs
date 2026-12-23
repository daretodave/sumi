//! Form controls and other built-in widgets (`forms` feature).
//!
//! Every control is expanded at DOM time into synthetic `sumi-*` child elements (value text, placeholder, check mark,
//! slider thumb, ...). The control keeps its own tag, so author selectors (`input[type=text]`, `:checked`, ...) still
//! match it. A small UA rule set (`ua_decls`, applied below author rules like any user-agent style) gives the controls
//! the look of Chrome's default light theme. Author `border` / `background` (or `appearance:none`) switch a control
//! to its "styled" box, the way browsers drop the native painting.

use crate::css::{parse_declarations, Declaration, Stylesheet};
use crate::html::{Dom, Node, NodeId, NodeKind};
use crate::selectors::matches_selector;
use std::collections::HashMap;

const ACC: &str = "var(--sumi-accent,#0075ff)";
const FONT: &str = "font-size:13.3333px;font-weight:400;font-style:normal;line-height:normal;letter-spacing:normal;text-transform:none;text-indent:0;word-spacing:normal;text-shadow:none;text-decoration:none;color:#000;white-space:normal;text-align:left;";

/// Maps pseudo-element selectors that the selector engine does not know onto the synthetic child elements.
pub fn prepare_css(css: &str) -> String {
    const MAP: &[(&str, &str)] = &[
        ("::-webkit-input-placeholder", ">sumi-ph"),
        ("::-moz-placeholder", ">sumi-ph"),
        ("::placeholder", ">sumi-ph"),
        ("::file-selector-button", ">sumi-fb"),
        ("::-webkit-file-upload-button", ">sumi-fb"),
        ("::-webkit-slider-runnable-track", ">sumi-track"),
        ("::-moz-range-track", ">sumi-track"),
        ("::-webkit-slider-thumb", ">sumi-trav>sumi-thumb"),
        ("::-moz-range-thumb", ">sumi-trav>sumi-thumb"),
        ("::-webkit-progress-bar", ">sumi-pbar"),
        ("::-webkit-progress-value", ">sumi-pbar>sumi-pval"),
        ("::-moz-progress-bar", ">sumi-pbar>sumi-pval"),
        ("::-webkit-meter-bar", ">sumi-pbar"),
        ("::-webkit-meter-optimum-value", ">sumi-pbar>sumi-pval"),
        ("::-webkit-meter-suboptimum-value", ">sumi-pbar>sumi-pval"),
        ("::-webkit-meter-even-less-good-value", ">sumi-pbar>sumi-pval"),
    ];
    if !css.contains("::") {
        return css.to_string();
    }
    let mut out = css.to_string();
    for (from, to) in MAP {
        if out.contains(from) {
            out = out.replace(from, to);
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Cascade-lite helpers
// ---------------------------------------------------------------------------------------------

/// Author declarations that apply to an element, lowest priority first.
fn declared(dom: &Dom, sheet: &Stylesheet, id: NodeId) -> Vec<(String, String)> {
    let mut v: Vec<(bool, u32, usize, String, String)> = vec![];
    for r in &sheet.rules {
        if r.selector.pseudo.is_some() || !matches_selector(&r.selector, dom, id) {
            continue;
        }
        for d in r.decls.iter() {
            v.push((d.important, r.selector.specificity, 1000 + r.order, d.name.clone(), d.value.clone()));
        }
    }
    if let Some(s) = dom.attr(id, "style") {
        for (i, d) in parse_declarations(s).into_iter().enumerate() {
            v.push((d.important, 100_000, i, d.name, d.value));
        }
    }
    v.sort_by_key(|x| (x.0, x.1, x.2));
    v.into_iter().map(|x| (x.3, x.4)).collect()
}

fn last<'a>(d: &'a [(String, String)], name: &str) -> Option<&'a str> {
    d.iter().rev().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
}

fn attr(dom: &Dom, id: NodeId, n: &str) -> Option<String> {
    dom.attr(id, n).map(|s| s.to_string())
}

fn has(dom: &Dom, id: NodeId, n: &str) -> bool {
    dom.attr(id, n).is_some()
}

fn set_attr(dom: &mut Dom, id: NodeId, k: &str, v: &str) {
    if let NodeKind::Element { attrs, .. } = &mut dom.nodes[id].kind {
        attrs.insert(k.to_string(), v.to_string());
    }
}

fn mk(dom: &mut Dom, parent: NodeId, tag: &str, style: &str) -> NodeId {
    let mut attrs = HashMap::new();
    if !style.is_empty() {
        attrs.insert("style".to_string(), style.to_string());
    }
    dom.nodes.push(Node { kind: NodeKind::Element { tag: tag.to_string(), attrs }, parent: Some(parent), children: vec![] });
    let id = dom.nodes.len() - 1;
    dom.nodes[parent].children.push(id);
    id
}

fn mk_text(dom: &mut Dom, parent: NodeId, t: &str) {
    dom.nodes.push(Node { kind: NodeKind::Text(t.to_string()), parent: Some(parent), children: vec![] });
    let id = dom.nodes.len() - 1;
    dom.nodes[parent].children.push(id);
}

fn mk_with_text(dom: &mut Dom, parent: NodeId, tag: &str, style: &str, t: &str) -> NodeId {
    let n = mk(dom, parent, tag, style);
    mk_text(dom, n, t);
    n
}

fn num(s: Option<String>) -> Option<f32> {
    s.and_then(|v| v.trim().parse::<f32>().ok()).filter(|v| v.is_finite())
}

fn fmt(v: f32) -> String {
    let s = format!("{:.3}", v);
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn input_type(dom: &Dom, id: NodeId) -> String {
    let t = dom.attr(id, "type").unwrap_or("text").trim().to_ascii_lowercase();
    match t.as_str() {
        "text" | "search" | "email" | "url" | "tel" | "number" | "password" | "date" | "time" | "datetime-local" | "month" | "week" | "checkbox" | "radio" | "range" | "color" | "file"
        | "submit" | "reset" | "button" | "hidden" | "image" => t,
        _ => "text".into(),
    }
}

// ---------------------------------------------------------------------------------------------
// DOM expansion
// ---------------------------------------------------------------------------------------------

pub fn expand(dom: &mut Dom, sheet: &Stylesheet, standards: bool) {
    let n = dom.nodes.len();
    for id in 0..n {
        let Some(tag) = dom.tag(id).map(|t| t.to_string()) else { continue };
        match tag.as_str() {
            "input" | "textarea" | "select" | "button" | "progress" | "meter" | "details" | "fieldset" | "dialog" | "hr" | "output" | "summary" => {}
            _ => continue,
        }
        // (an element nested in a skipped subtree such as <template> is harmless)
        let d = declared(dom, sheet, id);
        let appearance = last(&d, "appearance").or(last(&d, "-webkit-appearance")).map(|s| s.trim().to_ascii_lowercase());
        let none = appearance.as_deref() == Some("none");
        let styled = none
            || d.iter().any(|(n, _)| {
                (n.starts_with("border") && !n.contains("radius") && !n.contains("image")) || n == "background" || n == "background-color" || n == "background-image"
            });
        if none {
            set_attr(dom, id, "data-sumi-n", "1");
        }
        if styled {
            set_attr(dom, id, "data-sumi-s", "1");
        }
        // Default mode: auto-width controls are block flex items; keep them shrink-to-fit unless the parent is an explicit flex/grid box.
        if !standards {
            let explicit = dom.nodes[id].parent.is_some_and(|p| {
                let pd = declared(dom, sheet, p);
                matches!(last(&pd, "display").map(|s| s.trim()), Some(x) if x.contains("flex") || x.contains("grid"))
                    || last(&pd, "align-items").is_some()
                    || last(&pd, "flex-direction").is_some()
            });
            if !explicit {
                set_attr(dom, id, "data-sumi-ss", "1");
            }
        }
        match tag.as_str() {
            "input" => expand_input(dom, id, none),
            "textarea" => expand_textarea(dom, id),
            "select" => expand_select(dom, id, none),
            "button" => expand_button(dom, id, &d),
            "progress" => expand_progress(dom, id),
            "meter" => expand_meter(dom, id),
            "details" => expand_details(dom, id),
            "summary" => expand_summary(dom, id),
            "fieldset" => expand_fieldset(dom, sheet, id, &d),
            "dialog" => set_attr(dom, id, "data-sumi-f", "dialog"),
            "hr" => set_attr(dom, id, "data-sumi-f", "hr"),
            "output" => set_attr(dom, id, "data-sumi-f", "output"),
            _ => {}
        }
    }
}

fn clear_children(dom: &mut Dom, id: NodeId) {
    dom.nodes[id].children.clear();
}

fn expand_input(dom: &mut Dom, id: NodeId, none: bool) {
    let ty = input_type(dom, id);
    let value = attr(dom, id, "value");
    let disabled = has(dom, id, "disabled");
    clear_children(dom, id);
    match ty.as_str() {
        "hidden" => set_attr(dom, id, "data-sumi-f", "hidden"),
        "checkbox" => {
            set_attr(dom, id, "data-sumi-f", "checkbox");
            let checked = has(dom, id, "checked");
            let ind = has(dom, id, "indeterminate");
            if !none && (checked || ind) {
                if ind {
                    mk(dom, id, "sumi-mark", "left:2px;top:4.5px;width:7px;height:2px;border:0;background:#fff;transform:none");
                } else {
                    mk(dom, id, "sumi-mark", "");
                }
            }
        }
        "radio" => {
            set_attr(dom, id, "data-sumi-f", "radio");
        }
        "range" => {
            set_attr(dom, id, "data-sumi-f", "range");
            let min = num(attr(dom, id, "min")).unwrap_or(0.0);
            let mut max = num(attr(dom, id, "max")).unwrap_or(100.0);
            if max < min {
                max = min;
            }
            let mut v = num(value.clone()).unwrap_or(min + (max - min) / 2.0);
            let step = num(attr(dom, id, "step")).filter(|s| *s > 0.0).unwrap_or(1.0);
            v = (min + ((v - min) / step).round() * step).clamp(min, max);
            let p = if max > min { (v - min) / (max - min) * 100.0 } else { 0.0 };
            let off = if disabled { "#bfbfbf" } else { "#efefef" };
            let fill = if disabled { "#9b9b9b" } else { ACC };
            let tr = mk(dom, id, "sumi-track", &format!("background:linear-gradient(90deg,{fill} 0,{fill} {p}%,{off} {p}%,{off} 100%);background-origin:border-box", p = fmt(p)));
            let _ = tr;
            let trav = mk(dom, id, "sumi-trav", "");
            let thumb_bg = if disabled { "background:#9b9b9b" } else { "" };
            mk(dom, trav, "sumi-thumb", &format!("left:{}%;{}", fmt(p), thumb_bg));
        }
        "color" => {
            set_attr(dom, id, "data-sumi-f", "color");
            let c = value.filter(|v| v.len() == 7 && v.starts_with('#')).unwrap_or_else(|| "#000000".into());
            mk(dom, id, "sumi-swatch", &format!("background:{c}"));
        }
        "file" => {
            set_attr(dom, id, "data-sumi-f", "file");
            mk_with_text(dom, id, "sumi-fb", "", "Choose File");
            mk_with_text(dom, id, "sumi-ft", "", if has(dom, id, "multiple") { "No files chosen" } else { "No file chosen" });
        }
        "submit" | "reset" | "button" | "image" => {
            set_attr(dom, id, "data-sumi-f", "inputbtn");
            let label = match (ty.as_str(), value) {
                (_, Some(v)) if !v.is_empty() => v,
                ("submit", _) => "Submit".into(),
                ("reset", _) => "Reset".into(),
                _ => String::new(),
            };
            mk_text(dom, id, &label);
        }
        _ => {
            // text-like
            set_attr(dom, id, "data-sumi-f", "text");
            let size = if ty == "number" { 20.0 } else { num(attr(dom, id, "size")).filter(|s| *s >= 1.0).unwrap_or(20.0).floor() };
            set_attr(dom, id, "data-sumi-size", &fmt(size));
            let date_like = matches!(ty.as_str(), "date" | "time" | "datetime-local" | "month" | "week");
            let mut shown = value.clone().unwrap_or_default();
            let mut placeholder = false;
            if ty == "password" {
                shown = "\u{2022}".repeat(shown.chars().count());
            }
            if date_like {
                if shown.is_empty() {
                    shown = match ty.as_str() {
                        "date" => "mm/dd/yyyy",
                        "time" => "--:-- --",
                        "month" => "---------- ----",
                        "week" => "Week --, ----",
                        _ => "mm/dd/yyyy, --:-- --",
                    }
                    .into();
                } else {
                    shown = format_date(&ty, &shown);
                }
            } else if shown.is_empty() {
                if let Some(p) = attr(dom, id, "placeholder") {
                    shown = p;
                    placeholder = true;
                }
            }
            if shown.is_empty() {
                shown = "\u{200B}".into();
            }
            mk_with_text(dom, id, if placeholder { "sumi-ph" } else { "sumi-tx" }, "", &shown);
            if date_like {
                set_attr(dom, id, "data-sumi-date", &ty);
                mk(dom, id, "sumi-icon", "");
            }
        }
    }
}

fn format_date(ty: &str, v: &str) -> String {
    let p = |s: &str| s.parse::<u32>().ok();
    match ty {
        "date" => {
            let t: Vec<&str> = v.split('-').collect();
            if t.len() == 3 {
                if let (Some(_), Some(m), Some(d)) = (p(t[0]), p(t[1]), p(t[2])) {
                    return format!("{:02}/{:02}/{}", m, d, t[0]);
                }
            }
            "mm/dd/yyyy".into()
        }
        "time" => time_12(v).unwrap_or_else(|| "--:-- --".into()),
        "datetime-local" => {
            let mut it = v.splitn(2, 'T');
            let d = it.next().unwrap_or("");
            let t = it.next().unwrap_or("");
            format!("{}, {}", format_date("date", d), time_12(t).unwrap_or_else(|| "--:-- --".into()))
        }
        _ => v.to_string(),
    }
}

fn time_12(v: &str) -> Option<String> {
    let t: Vec<&str> = v.split(':').collect();
    if t.len() < 2 {
        return None;
    }
    let h = t[0].parse::<u32>().ok()?;
    let m = t[1].parse::<u32>().ok()?;
    let (h12, ap) = match h {
        0 => (12, "AM"),
        1..=11 => (h, "AM"),
        12 => (12, "PM"),
        _ => (h - 12, "PM"),
    };
    Some(format!("{:02}:{:02} {}", h12, m, ap))
}

fn expand_button(dom: &mut Dom, id: NodeId, d: &[(String, String)]) {
    set_attr(dom, id, "data-sumi-f", "button");
    if last(d, "display").is_some() {
        return; // the author lays the contents out (flex / grid)
    }
    // Inline content flows inside one centered block, which the button centers vertically.
    set_attr(dom, id, "data-sumi-bw", "1");
    let kids = std::mem::take(&mut dom.nodes[id].children);
    let w = mk(dom, id, "sumi-bc", "");
    dom.nodes[id].children.clear();
    for c in kids {
        dom.nodes[c].parent = Some(w);
        dom.nodes[w].children.push(c);
    }
    dom.nodes[id].children.push(w);
}

fn expand_textarea(dom: &mut Dom, id: NodeId) {
    set_attr(dom, id, "data-sumi-f", "textarea");
    let rows = num(attr(dom, id, "rows")).filter(|r| *r >= 1.0).unwrap_or(2.0).floor().min(200.0);
    let cols = num(attr(dom, id, "cols")).filter(|r| *r >= 1.0).unwrap_or(20.0).floor();
    set_attr(dom, id, "data-sumi-cols", &fmt(cols));
    let mut text = dom.text_content(id);
    if text.starts_with('\n') {
        text.remove(0);
    }
    let ph = attr(dom, id, "placeholder");
    clear_children(dom, id);
    // Sizer: `rows` invisible lines give the box its height in the engine's own line metrics.
    let sz = mk(dom, id, "sumi-sz", "");
    for _ in 0..(rows as usize) {
        mk_with_text(dom, sz, "sumi-sl", "", "\u{200B}");
    }
    if text.is_empty() {
        if let Some(p) = ph {
            mk_with_text(dom, id, "sumi-ph", "", &p);
        }
    } else {
        mk_with_text(dom, id, "sumi-tx", "", &text);
    }
}

fn expand_select(dom: &mut Dom, id: NodeId, none: bool) {
    set_attr(dom, id, "data-sumi-f", "select");
    // Collect options (with optgroup labels).
    struct Opt {
        label: String,
        selected: bool,
        group: Option<String>,
        disabled: bool,
        is_group_head: bool,
    }
    let mut opts: Vec<Opt> = vec![];
    fn walk(dom: &Dom, id: NodeId, group: Option<String>, out: &mut Vec<Opt>) {
        for &c in &dom.nodes[id].children {
            match dom.tag(c) {
                Some("option") => {
                    let label = dom.attr(c, "label").map(|s| s.to_string()).unwrap_or_else(|| dom.text_content(c).split_whitespace().collect::<Vec<_>>().join(" "));
                    out.push(Opt { label, selected: dom.attr(c, "selected").is_some(), group: group.clone(), disabled: dom.attr(c, "disabled").is_some(), is_group_head: false });
                }
                Some("optgroup") => {
                    let label = dom.attr(c, "label").unwrap_or("").to_string();
                    out.push(Opt { label: label.clone(), selected: false, group: None, disabled: true, is_group_head: true });
                    walk(dom, c, Some(label), out);
                }
                _ => {}
            }
        }
    }
    walk(dom, id, None, &mut opts);
    let multiple = has(dom, id, "multiple");
    let size = num(attr(dom, id, "size")).filter(|s| *s >= 1.0).map(|s| s.floor() as usize).unwrap_or(if multiple { 4 } else { 1 });
    clear_children(dom, id);
    if size <= 1 && !multiple {
        // Drop-down: the widest option sets the width (stacked invisible copies), the selected one is shown.
        let sel = opts.iter().position(|o| o.selected && !o.is_group_head).or_else(|| opts.iter().position(|o| !o.is_group_head && !o.disabled)).or_else(|| opts.iter().position(|o| !o.is_group_head));
        let sv = mk(dom, id, "sumi-sv", "");
        for (i, o) in opts.iter().enumerate().filter(|(_, o)| !o.is_group_head) {
            let vis = if Some(i) == sel { "" } else { "visibility:hidden" };
            mk_with_text(dom, sv, "sumi-so", vis, if o.label.is_empty() { "\u{200B}" } else { &o.label });
        }
        if opts.iter().all(|o| o.is_group_head) {
            mk_with_text(dom, sv, "sumi-so", "", "\u{200B}");
        }
        if !none {
            mk(dom, id, "sumi-arrow", "");
        }
    } else {
        set_attr(dom, id, "data-sumi-list", &size.to_string());
        let inner = mk(dom, id, "sumi-lb", "");
        let focus_less = true;
        let _ = focus_less;
        for o in opts.iter() {
            let tag = if o.is_group_head { "sumi-og" } else if o.selected { "sumi-opt-sel" } else { "sumi-opt" };
            let mut st = String::new();
            if o.group.is_some() {
                st.push_str("padding-left:20px;");
            }
            if o.disabled && !o.is_group_head {
                st.push_str("color:#6d6d6d;");
            }
            mk_with_text(dom, inner, tag, &st, if o.label.is_empty() { "\u{200B}" } else { &o.label });
        }
    }
}

fn expand_progress(dom: &mut Dom, id: NodeId) {
    set_attr(dom, id, "data-sumi-f", "progress");
    let max = num(attr(dom, id, "max")).filter(|m| *m > 0.0).unwrap_or(1.0);
    let val = num(attr(dom, id, "value"));
    clear_children(dom, id);
    let bar = mk(dom, id, "sumi-pbar", "");
    match val {
        Some(v) => {
            let p = (v / max).clamp(0.0, 1.0) * 100.0;
            mk(dom, bar, "sumi-pval", &format!("width:{}%", fmt(p)));
        }
        None => {
            mk(dom, bar, "sumi-pval", "width:30%;position:relative;left:35%");
        }
    }
}

fn expand_meter(dom: &mut Dom, id: NodeId) {
    set_attr(dom, id, "data-sumi-f", "meter");
    let min = num(attr(dom, id, "min")).unwrap_or(0.0);
    let max = num(attr(dom, id, "max")).unwrap_or(1.0).max(min);
    let v = num(attr(dom, id, "value")).unwrap_or(0.0).clamp(min, max);
    let low = num(attr(dom, id, "low")).unwrap_or(min).clamp(min, max);
    let high = num(attr(dom, id, "high")).unwrap_or(max).clamp(low, max);
    let opt = num(attr(dom, id, "optimum")).unwrap_or((min + max) / 2.0).clamp(min, max);
    clear_children(dom, id);
    let p = if max > min { (v - min) / (max - min) * 100.0 } else { 0.0 };
    // Region of the optimum, then the region of the value (spec: optimum / suboptimal / even less good).
    let region = |x: f32| if x < low { 0 } else if x > high { 2 } else { 1 };
    let (ro, rv) = (region(opt), region(v));
    let color = if ro == rv {
        "#107c10"
    } else if (ro as i32 - rv as i32).abs() == 1 {
        "#ffb900"
    } else {
        "#d83b01"
    };
    let bar = mk(dom, id, "sumi-pbar", "");
    mk(dom, bar, "sumi-pval", &format!("width:{}%;background:{}", fmt(p), color));
}

fn expand_details(dom: &mut Dom, id: NodeId) {
    set_attr(dom, id, "data-sumi-f", "details");
    let open = has(dom, id, "open");
    let kids = dom.nodes[id].children.clone();
    let first_summary = kids.iter().copied().find(|&c| dom.tag(c) == Some("summary"));
    if first_summary.is_none() {
        // Implicit summary.
        let s = mk_with_text(dom, id, "summary", "", "Details");
        dom.nodes[id].children.pop();
        dom.nodes[id].children.insert(0, s);
        set_attr(dom, s, "data-sumi-f", "summary");
        mk(dom, s, "sumi-tri", "");
        let t = dom.nodes[s].children.remove(1);
        dom.nodes[s].children.insert(0, t);
    }
    // Everything except the summary goes into a content wrapper that is hidden while closed.
    let kids = dom.nodes[id].children.clone();
    let summary = kids.iter().copied().find(|&c| dom.tag(c) == Some("summary"));
    let wrap = mk(dom, id, "sumi-dc", if open { "" } else { "display:none !important" });
    dom.nodes[id].children.pop();
    let mut keep = vec![];
    for c in kids {
        if Some(c) == summary {
            keep.push(c);
        } else {
            dom.nodes[c].parent = Some(wrap);
            dom.nodes[wrap].children.push(c);
        }
    }
    keep.push(wrap);
    dom.nodes[id].children = keep;
    if open {
        set_attr(dom, id, "data-sumi-open", "1");
    }
}

fn expand_summary(dom: &mut Dom, id: NodeId) {
    if has(dom, id, "data-sumi-f") {
        return;
    }
    let is_first = dom.nodes[id].parent.is_some_and(|p| dom.tag(p) == Some("details") && dom.nodes[p].children.iter().copied().find(|&c| dom.tag(c) == Some("summary")) == Some(id));
    if !is_first {
        return;
    }
    set_attr(dom, id, "data-sumi-f", "summary");
    let open = dom.nodes[id].parent.is_some_and(|p| has(dom, p, "open"));
    let tri = dom.nodes.len();
    dom.nodes.push(Node {
        kind: NodeKind::Element { tag: "sumi-tri".into(), attrs: HashMap::from([("data-open".to_string(), if open { "1".to_string() } else { String::new() })]) },
        parent: Some(id),
        children: vec![],
    });
    dom.nodes[id].children.insert(0, tri);
}

fn expand_fieldset(dom: &mut Dom, sheet: &Stylesheet, id: NodeId, d: &[(String, String)]) {
    set_attr(dom, id, "data-sumi-f", "fieldset");
    let kids = dom.nodes[id].children.clone();
    let Some(leg) = kids.iter().copied().find(|&c| dom.tag(c) == Some("legend")) else { return };
    let _ = sheet;
    // Resolve the fieldset's top border (author value or the UA groove) so the head row can redraw it around the legend.
    let (mut w, mut st, mut col) = ("2px".to_string(), "groove".to_string(), "#c0c0c0".to_string());
    let apply = |value: &str, w: &mut String, st: &mut String, col: &mut String, which: &str| {
        for tok in crate::css::split_top(value, ' ') {
            let t = tok.trim();
            if t.is_empty() {
                continue;
            }
            let is_style = matches!(t, "none" | "hidden" | "solid" | "double" | "groove" | "ridge" | "dashed" | "dotted" | "inset" | "outset");
            let is_w = t.ends_with("px") || t.ends_with("em") || matches!(t, "thin" | "medium" | "thick") || t.parse::<f32>().is_ok();
            match which {
                "all" if is_style => *st = t.into(),
                "all" if is_w => *w = t.into(),
                "all" => *col = t.into(),
                "w" => *w = t.into(),
                "s" => *st = t.into(),
                _ => *col = t.into(),
            }
        }
    };
    for (n, v) in d {
        match n.as_str() {
            "border" | "border-top" => apply(v, &mut w, &mut st, &mut col, "all"),
            "border-width" | "border-top-width" => apply(v.split_whitespace().next().unwrap_or(v), &mut w, &mut st, &mut col, "w"),
            "border-style" | "border-top-style" => apply(v.split_whitespace().next().unwrap_or(v), &mut w, &mut st, &mut col, "s"),
            "border-color" | "border-top-color" => apply(v.split_whitespace().next().unwrap_or(v), &mut w, &mut st, &mut col, "c"),
            _ => {}
        }
    }
    let line = format!("border-top:{w} {st} {col}");
    set_attr(dom, id, "data-sumi-lg", "1");
    // The head row replaces the top padding: pull it up by the fieldset's own padding-top and give that space back below.
    let mut pt = ".35em".to_string();
    for (n, v) in d {
        if n == "padding-top" || n == "padding" {
            if let Some(t) = v.split_whitespace().next() {
                if t.ends_with("px") || t.ends_with("em") || t.ends_with('%') || t == "0" {
                    pt = t.to_string();
                }
            }
        }
    }
    let head = mk(dom, id, "sumi-fh", &format!("margin-top:-{pt};margin-bottom:{pt}"));
    dom.nodes[id].children.pop();
    dom.nodes[id].children.insert(0, head);
    mk(dom, head, "sumi-fl", &line);
    // move the legend into the head row
    dom.nodes[id].children.retain(|&c| c != leg);
    dom.nodes[leg].parent = Some(head);
    dom.nodes[head].children.push(leg);
    mk(dom, head, "sumi-fr", &line);
}

// ---------------------------------------------------------------------------------------------
// UA rules
// ---------------------------------------------------------------------------------------------

fn decls(s: &str) -> Vec<Declaration> {
    parse_declarations(s)
}

/// User-agent declarations for form controls and their synthetic parts (empty for other elements).
pub fn ua_decls(dom: &Dom, id: NodeId) -> Vec<Declaration> {
    let Some(tag) = dom.tag(id) else { return vec![] };
    if tag.starts_with("sumi-") {
        return decls(&part_css(dom, id, tag));
    }
    if dom.attr(id, "data-sumi-hide").is_some() {
        return decls("display:none");
    }
    if dom.attr(id, "data-sumi-f").is_none() {
        return vec![];
    }
    decls(&root_css(dom, id, tag))
}

fn inl() -> &'static str {
    if crate::layout::standards::on() {
        "inline-flex"
    } else {
        "flex"
    }
}

fn inl_block() -> &'static str {
    "inline-block"
}

fn root_css(dom: &Dom, id: NodeId, tag: &str) -> String {
    let kind = dom.attr(id, "data-sumi-f").unwrap_or("");
    let styled = dom.attr(id, "data-sumi-s").is_some();
    let none = dom.attr(id, "data-sumi-n").is_some();
    let disabled = dom.attr(id, "disabled").is_some();
    let std = crate::layout::standards::on();
    let mut s = String::new();
    let fs = if dom.attr(id, "data-sumi-ss").is_some() { "align-self:flex-start;" } else { "" };
    let (border_c, bg_off, _txt_dis) = if disabled { ("#d0d0d0", "rgba(239,239,239,0.3)", "#545454") } else { ("#767676", "#efefef", "#000") };
    match kind {
        "hidden" => s.push_str("display:none"),
        "text" => {
            let size: f32 = dom.attr(id, "data-sumi-size").and_then(|v| v.parse().ok()).unwrap_or(20.0);
            let date = dom.attr(id, "data-sumi-date").is_some();
            s.push_str(FONT);
            s.push_str(&format!("display:{};align-items:center;box-sizing:content-box;margin:0;background-color:{};{}", inl(), if disabled { "rgba(239,239,239,0.3)" } else { "#fff" }, fs));
            if !date {
                s.push_str(&format!("width:{}em;", fmt(size * 0.5475 + 2.78)));
            }
            if styled {
                s.push_str(&format!("border:2px inset {border_c};padding:1px 2px;"));
            } else {
                s.push_str(&format!("border:2px solid transparent;outline:1px solid {border_c};outline-offset:-1px;border-radius:2px;padding:{};", if dom.attr(id, "data-sumi-date") == Some("time") { "2px 1px 2px 2px" } else if date { "1px 1px 1px 2px" } else { "1px 2px" }));
            }
            if disabled {
                s.push_str("color:#545454;");
            }
        }
        "textarea" => {
            let cols: f32 = dom.attr(id, "data-sumi-cols").and_then(|v| v.parse().ok()).unwrap_or(20.0);
            s.push_str(FONT);
            s.push_str(&format!(
                "display:{};box-sizing:content-box;position:relative;margin:0;overflow:hidden;background-color:{};width:calc({}em + 15px);{}",
                if std { "inline-block" } else { "block" },
                if disabled { "rgba(239,239,239,0.3)" } else { "#fff" },
                fmt(cols * 0.5475),
                fs
            ));
            if styled {
                s.push_str(&format!("border:1px solid {border_c};padding:2px;"));
            } else {
                s.push_str(&format!("border:1px solid {border_c};padding:2px;"));
            }
            if disabled {
                s.push_str("color:#545454;");
            }
        }
        "button" | "inputbtn" => {
            s.push_str(FONT);
            s.push_str(&format!(
                "display:{};align-items:center;justify-content:center;box-sizing:border-box;margin:0;text-align:center;background-color:{};color:{};{}",
                inl(),
                bg_off,
                if disabled { "rgba(16,16,16,0.3)" } else { "#000" },
                fs
            ));
            if styled {
                s.push_str(&format!("border:2px outset {border_c};padding:1px 6px;"));
            } else {
                s.push_str(&format!("border:2px solid transparent;outline:1px solid {border_c};outline-offset:-1px;border-radius:3px;padding:1px 6px;"));
            }
            if kind == "button" {
                if dom.attr(id, "data-sumi-bw").is_some() {
                    s.push_str("flex-direction:column;");
                } else {
                    s.push_str("display:inline-block;justify-content:normal;align-items:normal;text-align:left;width:fit-content;");
                }
            }
        }
        "select" => {
            s.push_str(FONT);
            let list = dom.attr(id, "data-sumi-list").and_then(|v| v.parse::<usize>().ok());
            s.push_str(&format!("box-sizing:border-box;margin:0;background-color:{};color:{};{}", if disabled { "rgba(239,239,239,0.3)" } else { "#fff" }, if disabled { "rgba(16,16,16,0.3)" } else { "#000" }, fs));
            match list {
                None => {
                    s.push_str(&format!("display:{};align-items:center;", inl()));
                    s.push_str(&format!("border:1px solid {border_c};padding:1px 4px;"));
                    if !styled {
                        s.push_str("border-radius:2px;");
                    }
                    if none {
                        s.push_str("padding:1px 4px;");
                    }
                }
                Some(n) => {
                    s.push_str(&format!("display:{};flex-direction:column;overflow:hidden;", if std { "inline-flex" } else { "flex" }));
                    s.push_str(&format!("border:1px solid {border_c};padding:0;border-radius:2px;height:{}px;", n * 17 + 2));
                    s.push_str("box-sizing:border-box;");
                }
            }
        }
        "checkbox" | "radio" => {
            let radio = kind == "radio";
            let checked = dom.attr(id, "checked").is_some();
            s.push_str(&format!(
                "display:{};box-sizing:border-box;width:13px;height:13px;position:relative;{}padding:0;{}",
                inl_block(),
                if radio { "margin:3px 3px 0 5px;" } else { "margin:3px 3px 3px 4px;" },
                fs
            ));
            if radio {
                s.push_str("border-radius:50%;");
            }
            if !none && !styled {
                let accent = if disabled { "#9b9b9b" } else { ACC };
                if radio {
                    if checked {
                        s.push_str(&format!("border:1px solid {accent};background:radial-gradient(circle at 50% 50%,{accent} 0,{accent} 3px,#fff 3.6px,#fff 100%);"));
                    } else {
                        s.push_str(&format!("border:1px solid {border_c};background-color:#fff;"));
                    }
                } else {
                    s.push_str("border-radius:2px;");
                    if checked || dom.attr(id, "indeterminate").is_some() {
                        s.push_str(&format!("border:1px solid {accent};background-color:{accent};"));
                    } else {
                        s.push_str(&format!("border:1px solid {border_c};background-color:#fff;"));
                    }
                }
            }
        }
        "range" => {
            s.push_str(&format!("display:{};box-sizing:content-box;position:relative;width:129px;height:16px;margin:2px;padding:0;border:0;background:none;{}", inl_block(), fs));
        }
        "color" => {
            s.push_str(&format!(
                "display:{};align-items:center;box-sizing:border-box;width:50px;height:27px;margin:0;padding:4px 2px;border:1px solid {border_c};border-radius:0;background-color:#efefef;{}",
                inl(),
                fs
            ));
        }
        "file" => {
            s.push_str(FONT);
            s.push_str(&format!("display:{};align-items:center;box-sizing:content-box;margin:0;padding:0;border:0;{}", inl(), fs));
        }
        "progress" => {
            s.push_str(&format!(
                "display:{};box-sizing:border-box;width:160px;height:16px;margin:0;vertical-align:-0.2em;{}",
                inl_block(),
                fs
            ));
            s.push_str("font-size:16px;");
        }
        "meter" => {
            s.push_str(&format!(
                "display:{};box-sizing:border-box;width:80px;height:16px;margin:0;vertical-align:-0.2em;{}",
                inl_block(),
                fs
            ));
        }
        "details" => {
            s.push_str("display:block");
        }
        "summary" => {
            s.push_str("display:block;position:relative;padding-left:18px");
        }
        "fieldset" => {
            if std || true {
                s.push_str("display:block;min-width:0;margin:0 2px;padding:.35em .75em .625em;border:2px groove #c0c0c0;");
            }
            if dom.attr(id, "data-sumi-lg").is_some() {
                s.push_str("border-top-width:0 !important;");
            }
            let _ = tag;
        }
        "dialog" => {
            if dom.attr(id, "open").is_some() {
                s.push_str("display:block;margin:0 auto;padding:1em;border:3px solid #000;background-color:#fff;color:#000;width:fit-content;box-sizing:border-box;");
            } else {
                s.push_str("display:none");
            }
        }
        "hr" => {
            s.push_str("display:block;margin:.5em 0;border:1px inset #9a9a9a;overflow:hidden;height:0;color:#808080");
        }
        "output" => {
            s.push_str("display:inline");
        }
        _ => {}
    }
    s
}

fn part_css(dom: &Dom, id: NodeId, tag: &str) -> String {
    let root = dom.nodes[id].parent;
    let rootd = |n: &str| root.is_some_and(|r| dom.attr(r, n).is_some());
    let reset = "margin:0 !important;padding:0 !important;box-sizing:border-box !important;";
    match tag {
        "sumi-tx" | "sumi-ph" => {
            let in_ta = root.is_some_and(|r| dom.attr(r, "data-sumi-f") == Some("textarea"));
            let ph = if tag == "sumi-ph" { "color:#757575;" } else { "" };
            if in_ta {
                format!(
                    "display:block;position:absolute;left:0;top:0;right:0;bottom:0;overflow:hidden;white-space:pre-wrap;overflow-wrap:break-word;padding-top:inherit !important;padding-right:inherit !important;padding-bottom:inherit !important;padding-left:inherit !important;margin:0 !important;box-sizing:border-box !important;{ph}"
                )
            } else {
                format!("display:block;flex:1 1 auto;min-width:0;white-space:pre;{reset}{ph}")
            }
        }
        "sumi-sz" => "display:block;visibility:hidden;margin:0 !important;padding:0 !important".into(),
        "sumi-sl" => "display:block;margin:0 !important;padding:0 !important;white-space:pre".into(),
        "sumi-icon" => "display:block;flex:none;width:13px;height:13px;margin:0 0 0 24px !important;padding:0 !important;box-sizing:border-box !important;border:2px solid #444;border-top-width:4px;border-radius:2px".into(),
        "sumi-mark" => {
            "display:block;position:absolute;left:3.2px;top:0.4px;width:3.2px;height:7px;box-sizing:border-box !important;margin:0 !important;padding:0 !important;border:solid #fff;border-width:0 2px 2px 0;transform:rotate(45deg)".into()
        }
        "sumi-track" => format!(
            "display:block;position:absolute;left:0;right:0;top:4px;height:8px;border-radius:4px;border:1px solid rgba(0,0,0,0.26);{}",
            "background:#efefef;margin:0 !important;padding:0 !important;box-sizing:border-box !important"
        ),
        "sumi-trav" => "display:block;position:absolute;left:0;right:15px;top:0;height:16px;margin:0 !important;padding:0 !important".into(),
        "sumi-thumb" => format!("display:block;position:absolute;top:0.5px;width:15px;height:15px;border-radius:50%;background:{ACC};margin:0 !important;padding:0 !important;box-sizing:border-box !important"),
        "sumi-swatch" => "display:block;flex:1;align-self:stretch;border:1px solid #777;margin:0 !important;padding:0 !important;box-sizing:border-box !important".into(),
        "sumi-fb" => format!(
            "display:block;background-color:#efefef;border:1px solid #767676;border-radius:3px;padding:1.5px 6px !important;margin:0 4px 0 0 !important;box-sizing:border-box !important;{FONT}"
        ),
        "sumi-ft" => "display:block;margin:0 !important;padding:0 !important".into(),
        "sumi-sv" => "display:grid;flex:1 1 auto;min-width:0;margin:0 !important;padding:0 !important;box-sizing:border-box !important".into(),
        "sumi-so" => "display:block;grid-row:1;grid-column:1;white-space:pre;margin:0 !important;padding:0 !important;box-sizing:border-box !important".into(),
        "sumi-arrow" => "display:block;flex:none;width:6px;height:6px;margin:-2px 2px 0 6px !important;padding:0 !important;box-sizing:border-box !important;border:solid #101010;border-width:0 2px 2px 0;transform:rotate(45deg)".into(),
        "sumi-lb" => "display:flex;flex-direction:column;margin:0 !important;padding:0 !important;box-sizing:border-box !important;overflow:hidden".into(),
        "sumi-opt" => "display:block;height:17px;flex:none;padding:0 2px 1px 2px !important;margin:0 !important;white-space:pre;box-sizing:border-box !important".into(),
        "sumi-opt-sel" => "display:block;height:17px;flex:none;padding:0 2px 1px 2px !important;margin:0 !important;white-space:pre;background-color:#cecece;box-sizing:border-box !important".into(),
        "sumi-og" => "display:block;height:17px;flex:none;font-weight:700;padding:0 2px 1px 2px !important;margin:0 !important;white-space:pre;box-sizing:border-box !important".into(),
        "sumi-pbar" => {
            let meter = root.is_some_and(|r| dom.attr(r, "data-sumi-f") == Some("meter"));
            let bc = if meter { "#cbcbcb" } else { "#b2b2b2" };
            format!("display:block;width:100%;height:8px;border:1px solid {bc};background:#efefef;border-radius:4px;overflow:hidden;margin:4px 0 0 0 !important;padding:0 !important;box-sizing:border-box !important")
        }
        "sumi-pval" => {
            let meter = root.is_some_and(|r| dom.attr(r, "data-sumi-f") == Some("meter"));
            let bg = if meter { "#107c10" } else { ACC };
            format!("display:block;height:100%;background:{bg};margin:0 !important;padding:0 !important;box-sizing:border-box !important")
        }
        "sumi-tri" => {
            let open = dom.attr(id, "data-open").is_some_and(|v| !v.is_empty());
            let _ = rootd;
            if open {
                "display:block;position:absolute;left:1px;top:.5em;width:0;height:0;margin:0 !important;padding:0 !important;box-sizing:content-box !important;border-style:solid;border-width:8px 4.5px 0 4.5px;border-color:#000 transparent transparent transparent".into()
            } else {
                "display:block;position:absolute;left:1px;top:.3em;width:0;height:0;margin:0 !important;padding:0 !important;box-sizing:content-box !important;border-style:solid;border-width:4.5px 0 4.5px 8px;border-color:transparent transparent transparent #000".into()
            }
        }
        "sumi-bc" => "display:block;text-align:center;margin:0 !important;padding:0 !important".into(),
        "sumi-dc" => "display:block;margin:0 !important;padding:0 !important".into(),
        "sumi-fh" => "display:flex;align-items:center;margin-left:-2px !important;margin-right:-2px !important;padding:0 !important;box-sizing:border-box !important".into(),
        "sumi-fl" => "display:block;width:14px;flex:none;height:0;margin:0 !important;padding:0 !important;box-sizing:border-box !important".into(),
        "sumi-fr" => "display:block;flex:1;height:0;margin:0 !important;padding:0 !important;box-sizing:border-box !important".into(),
        _ => String::new(),
    }
}

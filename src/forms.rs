//! Form controls and other built-in widgets (`forms` feature).
//!
//! Every control is expanded at DOM time into synthetic `sumi-*` child elements (value text, placeholder, check mark,
//! slider thumb, ...). The control keeps its own tag, so author selectors (`input[type=text]`, `:checked`, ...) still
//! match it. A small UA rule set (`ua_decls`, applied below author rules like any user-agent style) gives the controls
//! the look of Chrome's default light theme. Author `border` / `background` (or `appearance:none`) switch a control
//! to its "styled" box, the way browsers drop the native painting. Check boxes and radio buttons are the exception, in
//! browsers too: they keep their native look whatever the CSS says, and are painted as one picture (`Native`).

use crate::css::{parse_color, parse_declarations, Declaration, Len, Rgba, Stylesheet};
use crate::html::{Dom, Node, NodeId, NodeKind};
use crate::layout::LayoutTree;
use crate::paint::{rect_path, rrect_path, solid};
use crate::selectors::matches_selector;
use crate::style::{substitute_vars, Style};
use std::collections::HashMap;
use tiny_skia::{FillRule, Mask, PathBuilder, Pixmap, Stroke, Transform};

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
        ("::-webkit-slider-runnable-track", ">sumi-rail>sumi-track"),
        ("::-moz-range-track", ">sumi-rail>sumi-track"),
        ("::-webkit-slider-thumb", ">sumi-trav>sumi-thumb"),
        ("::-moz-range-thumb", ">sumi-trav>sumi-thumb"),
        ("::-webkit-progress-bar", ">sumi-pbar"),
        ("::-webkit-progress-value", ">sumi-pbar>sumi-pval"),
        ("::-moz-progress-bar", ">sumi-pbar>sumi-pval"),
        ("::-webkit-meter-bar", ">sumi-pbar"),
        ("::-webkit-meter-optimum-value", ">sumi-pbar>sumi-pval[data-m=\"0\"]"),
        ("::-webkit-meter-suboptimum-value", ">sumi-pbar>sumi-pval[data-m=\"1\"]"),
        ("::-webkit-meter-even-less-good-value", ">sumi-pbar>sumi-pval[data-m=\"2\"]"),
    ];
    if !css.contains("::") {
        return css.to_string();
    }
    let mut out = css.to_string();
    for (from, to) in MAP {
        while let Some(at) = out.find(from) {
            // `.form ::placeholder` means any element below .form
            let bare = out[..at].ends_with(|c: char| c.is_whitespace() || matches!(c, ',' | '{' | '}' | '(' | '>' | '+' | '~')) || at == 0;
            out.replace_range(at..at + from.len(), &format!("{}{to}", if bare { "*" } else { "" }));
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
            let pd = dom.nodes[id].parent.map(|p| declared(dom, sheet, p)).unwrap_or_default();
            let explicit = matches!(last(&pd, "display").map(|s| s.trim()), Some(x) if x.contains("flex") || x.contains("grid"))
                || last(&pd, "align-items").is_some()
                || last(&pd, "flex-direction").is_some();
            // With these alone the parent stacks its children as items, too.
            let stacks = ["gap", "row-gap", "column-gap", "justify-content", "flex-wrap", "flex-flow"].iter().any(|n| last(&pd, n).is_some());
            // In a line of text a control shrinks to fit by itself.
            let blocky = last(&d, "display").is_some_and(|v| !v.trim().starts_with("inline"))
                || d.iter().any(|(n, v)| matches!(n.as_str(), "flex" | "flex-grow") || (n.starts_with("margin") && v.contains("auto")));
            if !explicit && (blocky || stacks) {
                set_attr(dom, id, "data-sumi-ss", "1");
            }
        }
        match tag.as_str() {
            "input" => expand_input(dom, id),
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

fn expand_input(dom: &mut Dom, id: NodeId) {
    let ty = input_type(dom, id);
    let value = attr(dom, id, "value");
    let disabled = has(dom, id, "disabled");
    clear_children(dom, id);
    match ty.as_str() {
        "hidden" => set_attr(dom, id, "data-sumi-f", "hidden"),
        "checkbox" | "radio" => set_attr(dom, id, "data-sumi-f", &ty),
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
            let native = !has(dom, id, "data-sumi-n");
            let rail = mk(dom, id, "sumi-rail", "");
            let track = if native { format!("background:linear-gradient(90deg,{fill} 0,{fill} {p}%,{off} {p}%,{off} 100%);background-origin:border-box", p = fmt(p)) } else { String::new() };
            mk(dom, rail, "sumi-track", &track);
            let trav = mk(dom, id, "sumi-trav", "");
            let thumb_bg = if disabled { "background:#9b9b9b" } else { "" };
            mk(dom, trav, "sumi-thumb", &format!("--sumi-p:{p}%;--sumi-q:-{p}%;{thumb_bg}", p = fmt(p)));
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
    if last(d, "display").is_some_and(|v| v.contains("flex") || v.contains("grid")) {
        return; // the author lays the contents out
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
    let bar = mk(dom, id, "sumi-pbar", "");
    let value = mk(dom, bar, "sumi-pval", &format!("width:{}%", fmt(p)));
    set_attr(dom, value, "data-m", &(ro as i32 - rv as i32).abs().to_string());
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
    if tag == "label" {
        return decls("display:inline"); // beside its control, in the default mode too
    }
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

fn root_css(dom: &Dom, id: NodeId, tag: &str) -> String {
    let kind = dom.attr(id, "data-sumi-f").unwrap_or("");
    let styled = dom.attr(id, "data-sumi-s").is_some();
    let none = dom.attr(id, "data-sumi-n").is_some();
    let disabled = dom.attr(id, "disabled").is_some();
    let mut s = String::new();
    let fs = if dom.attr(id, "data-sumi-ss").is_some() { "align-self:flex-start;" } else { "" };
    let (border_c, bg_off, _txt_dis) = if disabled { ("#d0d0d0", "rgba(239,239,239,0.3)", "#545454") } else { ("#767676", "#efefef", "#000") };
    match kind {
        "hidden" => s.push_str("display:none"),
        "text" => {
            let size: f32 = dom.attr(id, "data-sumi-size").and_then(|v| v.parse().ok()).unwrap_or(20.0);
            let date = dom.attr(id, "data-sumi-date").is_some();
            s.push_str(FONT);
            s.push_str(&format!("display:inline-flex;align-items:center;box-sizing:content-box;margin:0;background-color:{};{}", if disabled { "rgba(239,239,239,0.3)" } else { "#fff" }, fs));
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
                "display:inline-block;box-sizing:content-box;position:relative;margin:0;overflow:hidden;background-color:{};width:calc({}em + 15px);{}",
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
                "display:inline-flex;align-items:center;justify-content:center;box-sizing:border-box;margin:0;text-align:center;background-color:{};color:{};{}",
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
                    // Room around the value and for the arrow comes on top of the author's padding.
                    s.push_str("display:inline-flex;align-items:center;position:relative;");
                    s.push_str(&format!("border:1px solid {border_c};padding:0;"));
                    if !styled {
                        s.push_str("border-radius:2px;");
                    }
                }
                Some(n) => {
                    s.push_str("display:inline-block;overflow:hidden;"); // a scroll box: it stands on its bottom edge
                    s.push_str(&format!("border:1px solid {border_c};padding:0;border-radius:2px;height:{}px;", n * 17 + 2));
                    s.push_str("box-sizing:border-box;");
                }
            }
        }
        "checkbox" | "radio" => {
            let margin = if kind == "radio" { "3px 3px 0 5px" } else { "3px 3px 3px 4px" };
            s.push_str(&format!("display:inline-block;box-sizing:border-box;margin:{margin};padding:0;{fs}"));
            if kind == "radio" && !none {
                s.push_str("border-radius:50%;");
            }
        }
        "range" => {
            s.push_str(&format!("display:inline-block;box-sizing:content-box;position:relative;width:129px;height:16px;margin:2px;padding:0;border:0;background:none;{}", fs));
        }
        "color" => {
            s.push_str(&format!(
                "display:inline-flex;align-items:center;box-sizing:border-box;width:50px;height:27px;margin:0;padding:4px 2px;border:1px solid {border_c};border-radius:0;background-color:#efefef;{}",
                fs
            ));
        }
        "file" => {
            s.push_str(FONT);
            s.push_str(&format!("display:inline-flex;align-items:center;box-sizing:content-box;margin:0;padding:0;border:0;{}", fs));
        }
        "progress" => {
            s.push_str(&format!(
                "display:inline-block;box-sizing:border-box;position:relative;width:10em;height:1em;margin:0;vertical-align:-0.2em;{}",
                fs
            ));
        }
        "meter" => {
            s.push_str(&format!(
                "display:inline-block;box-sizing:border-box;position:relative;width:5em;height:1em;margin:0;vertical-align:-0.2em;{}",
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
            s.push_str("display:block;min-width:0;margin:0 2px;padding:.35em .75em .625em;border:2px groove #c0c0c0;");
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
        // Two layers over the slider, so that a track and a thumb of any height stand in the middle.
        "sumi-rail" | "sumi-trav" => "display:flex;align-items:center;position:absolute;left:0;right:0;top:0;bottom:0;margin:0 !important;padding:0 !important".into(),
        "sumi-track" => {
            let native = root.and_then(|r| dom.nodes[r].parent).is_some_and(|r| dom.attr(r, "data-sumi-n").is_none());
            let look = if native { "height:8px;border-radius:4px;border:1px solid rgba(0,0,0,0.26);background:#efefef" } else { "height:16px" };
            format!("display:block;flex:1 1 auto;min-width:0;margin:0 !important;padding:0 !important;box-sizing:border-box !important;{look}")
        }
        "sumi-thumb" => format!(
            "display:block;flex:none;position:relative;left:var(--sumi-p);transform:translateX(var(--sumi-q));width:15px;height:15px;border-radius:50%;background:{ACC};margin:0 !important;padding:0 !important;box-sizing:border-box !important"
        ),
        "sumi-swatch" => "display:block;flex:1;align-self:stretch;border:1px solid #777;margin:0 !important;padding:0 !important;box-sizing:border-box !important".into(),
        "sumi-fb" => format!(
            "display:block;background-color:#efefef;border:1px solid #767676;border-radius:3px;padding:1.5px 6px !important;margin:0 4px 0 0 !important;box-sizing:border-box !important;{FONT}"
        ),
        "sumi-ft" => "display:block;margin:0 !important;padding:0 !important".into(),
        "sumi-sv" => {
            let room = if rootd("data-sumi-n") { "0" } else { "1px 18px 1px 4px" };
            format!("display:grid;flex:1 1 auto;min-width:0;margin:0 !important;padding:{room} !important;box-sizing:border-box !important")
        }
        "sumi-so" => "display:block;grid-row:1;grid-column:1;white-space:pre;margin:0 !important;padding:0 !important;box-sizing:border-box !important".into(),
        "sumi-arrow" => "display:block;position:absolute;right:6px;top:50%;width:6px;height:6px;margin:-5px 0 0 0 !important;padding:0 !important;box-sizing:border-box !important;border:solid #101010;border-width:0 2px 2px 0;transform:rotate(45deg)".into(),
        "sumi-lb" => "display:flex;flex-direction:column;margin:0 !important;padding:0 !important;box-sizing:border-box !important;overflow:hidden".into(),
        "sumi-opt" => "display:block;height:17px;flex:none;padding:0 2px 1px 2px !important;margin:0 !important;white-space:pre;box-sizing:border-box !important".into(),
        "sumi-opt-sel" => "display:block;height:17px;flex:none;padding:0 2px 1px 2px !important;margin:0 !important;white-space:pre;background-color:#cecece;box-sizing:border-box !important".into(),
        "sumi-og" => "display:block;height:17px;flex:none;font-weight:700;padding:0 2px 1px 2px !important;margin:0 !important;white-space:pre;box-sizing:border-box !important".into(),
        "sumi-pbar" | "sumi-pval" => {
            // In the native look the bar takes the middle half of the box. A styled one fills it, with the plain colors of the
            // browsers' style sheet until the author sets others.
            let bar = tag == "sumi-pbar";
            let control = if bar { root } else { root.and_then(|r| dom.nodes[r].parent) };
            let flag = |n: &str| control.and_then(|c| dom.attr(c, n));
            let (styled, meter) = (flag("data-sumi-s").is_some(), flag("data-sumi-f") == Some("meter"));
            let level = dom.attr(id, "data-m").and_then(|m| m.parse::<usize>().ok()).unwrap_or(0).min(2);
            let look = match (bar, styled, meter) {
                (true, false, _) => format!("position:absolute;left:0;right:0;top:25%;height:50%;border:1px solid {};background:#efefef;border-radius:40px;overflow:hidden;", if meter { "#cbcbcb" } else { "#b2b2b2" }),
                (true, true, false) => "width:100%;height:100%;background:#808080;".into(),
                (true, true, true) => "width:100%;height:100%;background:linear-gradient(#ddd,#eee 20%,#ccc 45%,#ccc 55%,#ddd);".into(),
                (false, false, false) => format!("height:100%;background:{ACC};"),
                (false, true, false) => "height:100%;background:#008000;".into(),
                (false, false, true) => format!("height:100%;background:{};", ["#107c10", "#ffb900", "#d83b01"][level]),
                (false, true, true) => {
                    let [a, b, c] = [["#ad7", "#cea", "#7a3"], ["#fe7", "#ffc", "#db3"], ["#f77", "#fcc", "#d44"]][level];
                    format!("height:100%;background:linear-gradient({a},{b} 20%,{c} 45%,{c} 55%,{a});")
                }
            };
            format!("display:block;{look}margin:0 !important;padding:0 !important;box-sizing:border-box !important")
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
        "sumi-bc" => "display:block;align-self:stretch;margin:0 !important;padding:0 !important".into(),
        "sumi-dc" => "display:block;margin:0 !important;padding:0 !important".into(),
        "sumi-fh" => "display:flex;align-items:center;margin-left:-2px !important;margin-right:-2px !important;padding:0 !important;box-sizing:border-box !important".into(),
        "sumi-fl" => "display:block;visibility:hidden;width:14px;flex:none;height:0;margin:0 !important;padding:0 !important;box-sizing:border-box !important".into(),
        "sumi-fr" => "display:block;visibility:hidden;flex:1;height:0;margin:0 !important;padding:0 !important;box-sizing:border-box !important".into(),
        _ => String::new(),
    }
}

// ---------------------------------------------------------------------------------------------
// Native check boxes and radio buttons
// ---------------------------------------------------------------------------------------------

/// The native look of a check box or radio button: one picture with a natural size, like an image. It is painted into the
/// middle of the box that the author's CSS makes. Padding, border and background of that box do not apply.
#[derive(Clone, Copy, Debug)]
pub struct Native {
    radio: bool,
    checked: bool,
    /// `indeterminate`: a dash instead of the check mark.
    mixed: bool,
    disabled: bool,
    accent: Rgba,
    /// Natural width and height.
    pub size: f32,
}

/// `display` only says how a control stands among its neighbors. Its value, arrow and icon stay in a row, whatever it is.
pub fn outer_display(mut decls: Vec<(String, String)>, dom: &Dom, id: NodeId) -> Vec<(String, String)> {
    let row = match dom.attr(id, "data-sumi-f") {
        Some("text" | "inputbtn" | "color" | "file") => true,
        Some("select") => !has(dom, id, "data-sumi-list"),
        Some("button") => has(dom, id, "data-sumi-bw"),
        _ => false,
    };
    for (_, v) in decls.iter_mut().filter(|(n, _)| row && n == "display") {
        match v.trim().to_ascii_lowercase().as_str() {
            "none" | "contents" => {}
            d if d.starts_with("inline") => *v = "inline-flex".into(),
            _ => *v = "flex".into(),
        }
    }
    decls
}

/// Whether an automatic width means "as wide as the content" for an element that is a block.
pub fn fits_content(dom: &Dom, id: NodeId) -> bool {
    matches!(dom.attr(id, "data-sumi-f"), Some("text" | "inputbtn" | "color" | "file" | "select" | "button"))
}

/// The frame of a `<fieldset>` starts in the middle of its `<legend>`, which interrupts the top line.
pub struct Legend {
    /// Where the frame starts.
    pub top: f32,
    /// The legend, seen from there: x, y, width, height.
    pub gap: [f32; 4],
    /// Style of the fieldset with its top border.
    pub style: Style,
    pub border: [f32; 4],
}

pub fn legend(tree: &LayoutTree, idx: usize) -> Option<Legend> {
    let b = &tree.boxes[idx];
    let head = &tree.boxes[*b.children.first().filter(|_| b.tag == "fieldset")?];
    let [line, legend, ..] = head.children[..] else { return None };
    if head.tag != "sumi-fh" {
        return None;
    }
    let (line, legend) = (&tree.boxes[line], &tree.boxes[legend]);
    let top = head.y + line.y;
    let mut style = (*b.style).clone();
    (style.border_width[0], style.border_style[0], style.border_color[0]) = (line.style.border_width[0], line.style.border_style[0], line.style.border_color[0]);
    Some(Legend {
        top,
        gap: [head.x + legend.x, head.y + legend.y - top, legend.w, legend.h],
        border: [line.border[0], b.border[1], b.border[2], b.border[3]],
        style,
    })
}

/// Last step of the cascade: controls whose native look the author's CSS cannot change.
pub fn finish(s: &mut Style, dom: &Dom, id: NodeId) {
    let kind = dom.attr(id, "data-sumi-f").unwrap_or("");
    if !matches!(kind, "checkbox" | "radio" | "range") || has(dom, id, "data-sumi-n") {
        return;
    }
    s.background_color = Rgba::TRANSPARENT;
    s.bg_images.clear();
    s.border_color = [Rgba::TRANSPARENT; 4];
    if kind == "range" {
        return; // its track and thumb are elements of their own
    }
    s.padding = [Len::Px(0.0); 4];
    s.border_width = [0.0; 4];
    let accent = substitute_vars(ACC, &s.custom, 0).and_then(|v| parse_color(v.trim(), s.color)).unwrap_or(rgb(0x0075ff, 1.0));
    let over_white = |v: f32| v * accent.a + 1.0 - accent.a;
    #[cfg(feature = "css-extra")]
    let zoom = crate::cssx::zoom_of(id);
    #[cfg(not(feature = "css-extra"))]
    let zoom = 1.0;
    s.native = Some(Native {
        radio: kind == "radio",
        checked: has(dom, id, "checked"),
        mixed: kind == "checkbox" && has(dom, id, "indeterminate"),
        disabled: has(dom, id, "disabled"),
        accent: Rgba { r: over_white(accent.r), g: over_white(accent.g), b: over_white(accent.b), a: 1.0 },
        size: 13.0 * zoom,
    });
}

fn rgb(v: u32, a: f32) -> Rgba {
    let part = |shift: u32| ((v >> shift) & 255) as f32 / 255.0;
    Rgba { r: part(16), g: part(8), b: part(0), a }
}

/// WCAG contrast ratio of two opaque colors.
fn contrast(a: Rgba, b: Rgba) -> f32 {
    let linear = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    let lum = |c: Rgba| 0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b) + 0.05;
    let (a, b) = (lum(a), lum(b));
    a.max(b) / a.min(b)
}

/// Paints the control into a box of `w` x `h`: the largest square that fits, centered. The outline is 1px at any size, the
/// mark grows with the square. Geometry and colors are Chrome's.
pub fn paint(n: &Native, w: f32, h: f32, target: &mut Pixmap, ts: Transform, clip: Option<&Mask>) {
    let mut side = w.min(h);
    let (mut x, mut y) = ((w - side) / 2.0, (h - side) / 2.0);
    if ts.kx == 0.0 && ts.ky == 0.0 && ts.sx > 0.0 && ts.sx == ts.sy {
        // Whole device pixels keep the outline sharp.
        x = ((x * ts.sx + ts.tx).round() - ts.tx) / ts.sx;
        y = ((y * ts.sy + ts.ty).round() - ts.ty) / ts.sy;
        side = (side * ts.sx).round() / ts.sx;
    }
    let on = n.checked || n.mixed;
    let (white, dark) = (rgb(0xffffff, 1.0), rgb(0x3b3b3b, 1.0));
    // On a light accent color a white mark could not be seen.
    let flip = on && contrast(white, n.accent) < 3.0 && contrast(dark, n.accent) > contrast(white, n.accent);
    let (paper, ink, mark) = match n.disabled {
        true => (rgb(0xf5f5f5, 0.682), rgb(0x767676, 0.302), rgb(0xffffff, 0.6)),
        false => {
            let paper = if flip { dark } else { white };
            (paper, if on { n.accent } else { rgb(0x767676, 1.0) }, paper)
        }
    };
    let radius = if n.radio { side / 2.0 } else { 2.0 };
    // A rounded rectangle inside the square, `dx` and `dy` away from its edges.
    let shape = |dx: f32, dy: f32| {
        let (w, h) = (side - 2.0 * dx, side - 2.0 * dy);
        rrect_path(x + dx, y + dy, w, h, &[(radius.min(w / 2.0).min(h / 2.0), radius.min(w / 2.0).min(h / 2.0)); 4])
    };
    let mut fill = |path: Option<tiny_skia::Path>, c: Rgba| {
        if let Some(p) = path {
            target.fill_path(&p, &solid(c), FillRule::Winding, ts, clip);
        }
    };
    if side <= 2.0 {
        return fill(rect_path(x, y, side, side), ink);
    }
    fill(shape(0.2, 0.2), paper);
    if on && !n.radio {
        fill(shape(0.0, 0.0), ink);
    }
    if on && n.radio {
        fill(shape(0.2 * side, 0.2 * side), ink);
    }
    if n.mixed {
        fill(shape(side * 2.0 / 13.0, side * 5.0 / 13.0), mark);
    }
    let mut stroke = |path: Option<tiny_skia::Path>, width: f32, c: Rgba| {
        if let Some(p) = path {
            target.stroke_path(&p, &solid(c), &Stroke { width, ..Stroke::default() }, ts, clip);
        }
    };
    if n.radio || !on {
        stroke(shape(0.5, 0.5), 1.0, ink);
    } else if !n.mixed {
        let mut check = PathBuilder::new();
        check.move_to(x + 0.2 * side, y + 0.5 * side);
        check.line_to(x + 0.4 * side, y + 0.7 * side);
        check.line_to(x + 0.8 * side, y + 0.2 * side);
        stroke(check.finish(), 0.16 * side, mark);
    }
}

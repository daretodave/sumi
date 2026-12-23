//! script: optional inline JavaScript (cargo feature `script`).
//!
//! The JS engine is `boa_engine` (pure Rust). The DOM is a small JavaScript layer (`script_dom.js`) written over a
//! handful of native primitives (`__n(op, ...)`) that read and edit Sumi's own arena DOM ([`crate::html::Dom`]).
//! Scripts run once, in document order, after parsing and before styling/layout. There is no network, file or
//! host access: the engine is created bare and only the primitives below are exposed.
//!
//! Limits: loop-iteration and recursion limits in the engine, a wall-clock budget checked between scripts and tasks,
//! a virtual timer clock (1000 tasks / 10 virtual seconds), and a cap on nodes created by scripts.

use crate::Options;
use crate::html::{Dom, Node, NodeId, NodeKind};
use boa_engine::object::builtins::JsArray;
use boa_engine::{Context, JsError, JsNativeError, JsResult, JsString, JsValue, NativeFunction, Source, js_string};
use std::cell::RefCell;
use std::collections::HashMap;

/// Most nodes a page's scripts may create (elements, text, clones, parsed fragments).
pub const MAX_CREATED_NODES: usize = 50_000;
/// Most timer/animation-frame tasks run per render.
pub const MAX_TASKS: usize = 1000;
/// Virtual milliseconds the timer clock may advance.
pub const MAX_VIRTUAL_MS: u32 = 10_000;
/// Wall-clock budget for all scripts of one render (checked between scripts and tasks).
pub const WALL_BUDGET_MS: u128 = 3000;
const LOOP_LIMIT: u64 = 1_000_000;
const RECURSION_LIMIT: usize = 400;
const MAX_LOG_ENTRIES: usize = 500;

const PRELUDE: &str = include_str!("script_dom.js");

/// Console output and script errors of the last render on this thread.
#[derive(Clone, Debug, Default)]
pub struct ScriptLog {
    /// `(level, message)`, level is one of log, info, warn, error, debug.
    pub console: Vec<(String, String)>,
    pub errors: Vec<String>,
}

struct State {
    #[cfg(not(target_arch = "wasm32"))]
    start: std::time::Instant,
    dom: Dom,
    created: usize,
    log: ScriptLog,
}

thread_local! {
    static ST: RefCell<Option<State>> = const { RefCell::new(None) };
    static LAST: RefCell<ScriptLog> = RefCell::new(ScriptLog::default());
}

/// Console output and errors collected by the last render on the calling thread.
pub fn last_log() -> ScriptLog {
    LAST.with(|l| l.borrow().clone())
}

/// [`last_log`] as JSON: `{ "console": [{"level","text"}], "errors": ["..."] }`.
pub fn log_json() -> serde_json::Value {
    let l = last_log();
    serde_json::json!({
        "console": l.console.iter().map(|(a, b)| serde_json::json!({"level": a, "text": b})).collect::<Vec<_>>(),
        "errors": l.errors,
    })
}

fn st<R>(f: impl FnOnce(&mut State) -> R) -> R {
    ST.with(|s| f(s.borrow_mut().as_mut().expect("script state")))
}

fn runnable(dom: &Dom, id: NodeId) -> bool {
    if dom.attr(id, "src").is_some() {
        return false;
    }
    match dom.attr(id, "type").map(|t| t.trim().to_ascii_lowercase()) {
        None => true,
        Some(t) => matches!(
            t.as_str(),
            "" | "module" | "text/javascript" | "application/javascript" | "text/ecmascript" | "application/ecmascript" | "text/jscript" | "text/babel-not"
        ),
    }
}

fn record_error(e: &JsError, ctx: &mut Context) -> String {
    let msg = match e.clone().into_opaque(ctx).map_err(|_| ()).and_then(|v| v.to_string(ctx).map_err(|_| ())) {
        Ok(s) => s.to_std_string_escaped(),
        Err(_) => e.to_string(),
    };
    let msg = msg.lines().next().unwrap_or("").to_string(); // drop the engine's stack trace
    st(|s| {
        if s.log.errors.len() < MAX_LOG_ENTRIES {
            s.log.errors.push(msg.chars().take(2000).collect());
        }
    });
    msg
}

/// Runs the page's inline scripts against `dom` (replaced by the edited, compacted tree).
pub fn run(dom: &mut Dom, opts: &Options) {
    let scripts: Vec<NodeId> = (0..dom.nodes.len()).filter(|&i| dom.tag(i) == Some("script") && runnable(dom, i)).collect();
    // Document order = arena order from the parser (all nodes are pushed in order); scripts are collected before any edit.
    let taken = std::mem::take(dom);
        ST.with(|s| *s.borrow_mut() = Some(State {
        #[cfg(not(target_arch = "wasm32"))]
        start: std::time::Instant::now(),
        dom: taken,
        created: 0,
        log: ScriptLog::default(),
    }));
    // The wasm build has no clock (Instant panics on wasm32-unknown-unknown); engine limits still apply there.
    #[cfg(not(target_arch = "wasm32"))]
    let t0 = std::time::Instant::now();
    let over = || {
        #[cfg(not(target_arch = "wasm32"))]
        {
            t0.elapsed().as_millis() > WALL_BUDGET_MS
        }
        #[cfg(target_arch = "wasm32")]
        {
            false
        }
    };

    let mut ctx = Context::default();
    {
        let l = ctx.runtime_limits_mut();
        l.set_loop_iteration_limit(LOOP_LIMIT);
        l.set_recursion_limit(RECURSION_LIMIT);
        l.set_stack_size_limit(16 * 1024);
    }
    let ok = ctx.register_global_callable(js_string!("__n"), 4, NativeFunction::from_fn_ptr(op)).is_ok() && {
        let env = format!(
            "globalThis.__env={{w:{},h:{},dpr:{}}};",
            opts.width as f64,
            opts.height.unwrap_or(630.0) as f64,
            opts.scale as f64
        );
        ctx.eval(Source::from_bytes(env.as_bytes())).is_ok()
    };
    let booted = ok
        && match ctx.eval(Source::from_bytes(PRELUDE)) {
            Ok(_) => true,
            Err(e) => {
                record_error(&e, &mut ctx);
                false
            }
        };
    if booted {
        for id in scripts {
            if over() {
                st(|s| s.log.errors.push("script budget exceeded: remaining scripts skipped".into()));
                break;
            }
            let text = st(|s| s.dom.text_content(id));
            let _ = ctx.eval(Source::from_bytes(format!("__setCur({id})").as_bytes()));
            if let Err(e) = ctx.eval(Source::from_bytes(text.as_bytes())) {
                record_error(&e, &mut ctx);
            }
            let _ = ctx.run_jobs();
        }
        let _ = ctx.eval(Source::from_bytes(b"__setCur(-1)"));
        let mut tasks = 0usize;
        let drain = |ctx: &mut Context, tasks: &mut usize| {
            let _ = ctx.run_jobs();
            while *tasks < MAX_TASKS && !over() {
                match ctx.eval(Source::from_bytes(format!("__tick({MAX_VIRTUAL_MS})").as_bytes())) {
                    Ok(v) if v.to_boolean() => {}
                    Ok(_) => break,
                    Err(e) => {
                        record_error(&e, ctx);
                        break;
                    }
                }
                *tasks += 1;
                let _ = ctx.run_jobs();
            }
            if *tasks >= MAX_TASKS {
                st(|s| {
                    if !s.log.errors.iter().any(|e| e.starts_with("timer task limit")) {
                        s.log.errors.push(format!("timer task limit ({MAX_TASKS}) reached: remaining timers dropped"));
                    }
                });
            }
        };
        for phase in ["__phase('interactive')", "__phase('complete')"] {
            if let Err(e) = ctx.eval(Source::from_bytes(phase.as_bytes())) {
                record_error(&e, &mut ctx);
            }
            drain(&mut ctx, &mut tasks);
        }
    }
    let state = ST.with(|s| s.borrow_mut().take()).expect("script state");
    LAST.with(|l| *l.borrow_mut() = state.log);
    *dom = compact(state.dom);
}

/// Rebuilds the arena in document order, dropping detached nodes. Style computation relies on parents having lower
/// ids than their children, which script edits (moves, appends) do not preserve.
fn compact(old: Dom) -> Dom {
    let mut out = Dom { nodes: vec![Node { kind: NodeKind::Document, parent: None, children: vec![] }] };
    fn walk(old: &Dom, out: &mut Dom, id: NodeId, new_parent: NodeId) {
        for &c in &old.nodes[id].children {
            let nid = out.nodes.len();
            out.nodes.push(Node { kind: old.nodes[c].kind.clone(), parent: Some(new_parent), children: vec![] });
            out.nodes[new_parent].children.push(nid);
            walk(old, out, c, nid);
        }
    }
    walk(&old, &mut out, 0, 0);
    out
}

// ---- native primitives -------------------------------------------------------------------------------------

fn num(a: &[JsValue], i: usize, ctx: &mut Context) -> JsResult<i32> {
    a.get(i).cloned().unwrap_or(JsValue::undefined()).to_i32(ctx)
}
fn text(a: &[JsValue], i: usize, ctx: &mut Context) -> JsResult<String> {
    Ok(a.get(i).cloned().unwrap_or(JsValue::undefined()).to_string(ctx)?.to_std_string_escaped())
}
fn js_str(s: &str) -> JsValue {
    JsValue::from(JsString::from(s))
}
fn ids(v: Vec<NodeId>, ctx: &mut Context) -> JsValue {
    JsArray::from_iter(v.into_iter().map(|i| JsValue::from(i as i32)), ctx).into()
}
fn range_err(m: &str) -> JsError {
    JsNativeError::range().with_message(m.to_string()).into()
}

fn new_node(s: &mut State, kind: NodeKind) -> JsResult<NodeId> {
    if s.created >= MAX_CREATED_NODES {
        return Err(range_err("node limit exceeded"));
    }
    s.created += 1;
    s.dom.nodes.push(Node { kind, parent: None, children: vec![] });
    Ok(s.dom.nodes.len() - 1)
}

fn detach(dom: &mut Dom, id: NodeId) {
    if let Some(p) = dom.nodes[id].parent.take() {
        dom.nodes[p].children.retain(|&c| c != id);
    }
}

fn is_container(dom: &Dom, id: NodeId) -> bool {
    matches!(dom.nodes[id].kind, NodeKind::Element { .. } | NodeKind::Document)
}

fn insert(dom: &mut Dom, parent: NodeId, child: NodeId, before: Option<NodeId>) -> bool {
    if child >= dom.nodes.len() || parent >= dom.nodes.len() || child == 0 || !is_container(dom, parent) {
        return false;
    }
    // cycle check
    let mut cur = Some(parent);
    while let Some(c) = cur {
        if c == child {
            return false;
        }
        cur = dom.nodes[c].parent;
    }
    let moving: Vec<NodeId> = if matches!(dom.nodes[child].kind, NodeKind::Document) { dom.nodes[child].children.clone() } else { vec![child] };
    for m in &moving {
        detach(dom, *m);
    }
    let mut pos = match before {
        Some(b) => dom.nodes[parent].children.iter().position(|&c| c == b).unwrap_or(dom.nodes[parent].children.len()),
        None => dom.nodes[parent].children.len(),
    };
    for m in moving {
        dom.nodes[m].parent = Some(parent);
        dom.nodes[parent].children.insert(pos, m);
        pos += 1;
    }
    true
}

fn clone_node(s: &mut State, id: NodeId, deep: bool) -> JsResult<NodeId> {
    let kind = s.dom.nodes[id].kind.clone();
    let kids = if deep { s.dom.nodes[id].children.clone() } else { vec![] };
    let nid = new_node(s, kind)?;
    for c in kids {
        let k = clone_node(s, c, true)?;
        s.dom.nodes[k].parent = Some(nid);
        s.dom.nodes[nid].children.push(k);
    }
    Ok(nid)
}

fn import(s: &mut State, src: &Dom, id: NodeId, parent: NodeId) -> JsResult<()> {
    for &c in &src.nodes[id].children {
        let k = new_node(s, src.nodes[c].kind.clone())?;
        s.dom.nodes[k].parent = Some(parent);
        s.dom.nodes[parent].children.push(k);
        import(s, src, c, k)?;
    }
    Ok(())
}

fn esc_text(s: &str, out: &mut String) {
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\u{a0}' => out.push_str("&nbsp;"),
            c => out.push(c),
        }
    }
}

fn serialize(dom: &Dom, id: NodeId, outer: bool, out: &mut String) {
    match &dom.nodes[id].kind {
        NodeKind::Text(t) => {
            let raw = dom.nodes[id].parent.and_then(|p| dom.tag(p)).is_some_and(|t| matches!(t, "script" | "style"));
            if raw {
                out.push_str(t)
            } else {
                esc_text(t, out)
            }
        }
        NodeKind::Document => {
            for &c in &dom.nodes[id].children {
                serialize(dom, c, true, out);
            }
        }
        NodeKind::Element { tag, attrs } => {
            if outer {
                out.push('<');
                out.push_str(tag);
                let mut keys: Vec<&String> = attrs.keys().collect();
                keys.sort();
                for k in keys {
                    out.push(' ');
                    out.push_str(k);
                    out.push_str("=\"");
                    out.push_str(&attrs[k].replace('&', "&amp;").replace('"', "&quot;").replace('\u{a0}', "&nbsp;"));
                    out.push('"');
                }
                out.push('>');
            }
            let void = matches!(tag.as_str(), "area" | "base" | "br" | "col" | "embed" | "hr" | "img" | "input" | "link" | "meta" | "source" | "track" | "wbr");
            if !void {
                for &c in &dom.nodes[id].children {
                    serialize(dom, c, true, out);
                }
                if outer {
                    out.push_str("</");
                    out.push_str(tag);
                    out.push('>');
                }
            }
        }
    }
}

/// Splits a selector list on top-level commas and parses each member.
fn parse_list(sel: &str) -> Option<Vec<crate::css::Selector>> {
    let mut out = vec![];
    let (mut depth, mut start, mut q) = (0i32, 0usize, None::<char>);
    let chars: Vec<(usize, char)> = sel.char_indices().collect();
    for &(i, c) in &chars {
        match (q, c) {
            (Some(qc), c) if c == qc => q = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => q = Some(c),
            (None, '(' | '[') => depth += 1,
            (None, ')' | ']') => depth -= 1,
            (None, ',') if depth == 0 => {
                out.push(crate::css::parse_selector(&sel[start..i])?);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(crate::css::parse_selector(&sel[start..])?);
    Some(out)
}

fn query(dom: &Dom, root: NodeId, sels: &[crate::css::Selector], first: bool, out: &mut Vec<NodeId>) -> bool {
    for &c in &dom.nodes[root].children {
        if let NodeKind::Element { tag, .. } = &dom.nodes[c].kind {
            if !crate::selectors::is_synthetic(tag) && sels.iter().any(|s| crate::css::selector_matches(s, dom, c)) {
                out.push(c);
                if first {
                    return true;
                }
            }
        }
        if query(dom, c, sels, first, out) {
            return true;
        }
    }
    false
}

fn op(_this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    // Sticky wall-clock check on every DOM call, so a script cannot run past the budget by looping over the DOM.
    #[cfg(not(target_arch = "wasm32"))]
    if st(|s| s.start.elapsed().as_millis() > WALL_BUDGET_MS) {
        return Err(JsNativeError::error().with_message("script time budget exceeded").into());
    }
    let code = num(a, 0, ctx)?;
    let valid = |id: i32, s: &State| id >= 0 && (id as usize) < s.dom.nodes.len();
    Ok(match code {
        1 => {
            let tag = text(a, 1, ctx)?.to_ascii_lowercase();
            let id = st(|s| new_node(s, NodeKind::Element { tag, attrs: HashMap::new() }))?;
            JsValue::from(id as i32)
        }
        2 => {
            let t = text(a, 1, ctx)?;
            JsValue::from(st(|s| new_node(s, NodeKind::Text(t)))? as i32)
        }
        3 => JsValue::from(st(|s| new_node(s, NodeKind::Document))? as i32),
        4 => {
            let id = num(a, 1, ctx)?;
            st(|s| {
                if !valid(id, s) {
                    return JsValue::from(0);
                }
                JsValue::from(match s.dom.nodes[id as usize].kind {
                    NodeKind::Element { .. } => 1,
                    NodeKind::Text(_) => 3,
                    NodeKind::Document if id == 0 => 9,
                    NodeKind::Document => 11,
                })
            })
        }
        5 => {
            let id = num(a, 1, ctx)?;
            st(|s| if valid(id, s) { s.dom.tag(id as usize).map(js_str).unwrap_or(JsValue::undefined()) } else { JsValue::undefined() })
        }
        6 => {
            let id = num(a, 1, ctx)?;
            JsValue::from(st(|s| if valid(id, s) { s.dom.nodes[id as usize].parent.map_or(-1, |p| p as i32) } else { -1 }))
        }
        7 => {
            let id = num(a, 1, ctx)?;
            let v = st(|s| if valid(id, s) { s.dom.nodes[id as usize].children.clone() } else { vec![] });
            ids(v, ctx)
        }
        8 => {
            let (p, c, b) = (num(a, 1, ctx)?, num(a, 2, ctx)?, num(a, 3, ctx)?);
            JsValue::from(st(|s| {
                valid(p, s) && valid(c, s) && (b < 0 || valid(b, s)) && insert(&mut s.dom, p as usize, c as usize, (b >= 0).then_some(b as usize))
            }))
        }
        9 => {
            let id = num(a, 1, ctx)?;
            st(|s| {
                if valid(id, s) && id != 0 {
                    detach(&mut s.dom, id as usize)
                }
            });
            JsValue::undefined()
        }
        10 => {
            let (id, name) = (num(a, 1, ctx)?, text(a, 2, ctx)?);
            st(|s| if valid(id, s) { s.dom.attr(id as usize, &name).map(js_str).unwrap_or(JsValue::undefined()) } else { JsValue::undefined() })
        }
        11 => {
            let (id, name, val) = (num(a, 1, ctx)?, text(a, 2, ctx)?, text(a, 3, ctx)?);
            st(|s| {
                if valid(id, s) {
                    if let NodeKind::Element { attrs, .. } = &mut s.dom.nodes[id as usize].kind {
                        attrs.insert(name, val);
                    }
                }
            });
            JsValue::undefined()
        }
        12 => {
            let (id, name) = (num(a, 1, ctx)?, text(a, 2, ctx)?);
            st(|s| {
                if valid(id, s) {
                    if let NodeKind::Element { attrs, .. } = &mut s.dom.nodes[id as usize].kind {
                        attrs.remove(&name);
                    }
                }
            });
            JsValue::undefined()
        }
        13 => {
            let id = num(a, 1, ctx)?;
            let mut names: Vec<String> = st(|s| match valid(id, s).then(|| &s.dom.nodes[id as usize].kind) {
                Some(NodeKind::Element { attrs, .. }) => attrs.keys().cloned().collect(),
                _ => vec![],
            });
            names.sort();
            JsArray::from_iter(names.iter().map(|n| js_str(n)), ctx).into()
        }
        14 => {
            let id = num(a, 1, ctx)?;
            st(|s| match valid(id, s).then(|| &s.dom.nodes[id as usize].kind) {
                Some(NodeKind::Text(t)) => js_str(t),
                _ => js_str(""),
            })
        }
        15 => {
            let (id, v) = (num(a, 1, ctx)?, text(a, 2, ctx)?);
            st(|s| {
                if valid(id, s) {
                    if let NodeKind::Text(t) = &mut s.dom.nodes[id as usize].kind {
                        *t = v;
                    }
                }
            });
            JsValue::undefined()
        }
        16 => {
            let html = text(a, 1, ctx)?;
            let sub = crate::html::parse(&html);
            let id = st(|s| -> JsResult<NodeId> {
                let f = new_node(s, NodeKind::Document)?;
                import(s, &sub, 0, f)?;
                Ok(f)
            })?;
            JsValue::from(id as i32)
        }
        17 => {
            let (id, outer) = (num(a, 1, ctx)?, num(a, 2, ctx)? != 0);
            st(|s| {
                let mut o = String::new();
                if valid(id, s) {
                    serialize(&s.dom, id as usize, outer, &mut o);
                }
                js_str(&o)
            })
        }
        18 | 19 => {
            let (id, sel) = (num(a, 1, ctx)?, text(a, 2, ctx)?);
            let Some(list) = parse_list(&sel) else {
                return Err(JsNativeError::syntax().with_message(format!("'{sel}' is not a valid selector")).into());
            };
            if code == 18 {
                return Ok(JsValue::from(st(|s| valid(id, s) && list.iter().any(|q| crate::css::selector_matches(q, &s.dom, id as usize)))));
            }
            let first = num(a, 3, ctx)? != 0;
            let v = st(|s| {
                let mut out = vec![];
                if valid(id, s) {
                    query(&s.dom, id as usize, &list, first, &mut out);
                }
                out
            });
            ids(v, ctx)
        }
        20 => {
            let (id, deep) = (num(a, 1, ctx)?, num(a, 2, ctx)? != 0);
            let n = st(|s| if valid(id, s) { clone_node(s, id as usize, deep).map(|n| n as i32) } else { Ok(-1) })?;
            JsValue::from(n)
        }
        21 => {
            let id = num(a, 1, ctx)?;
            st(|s| js_str(&if valid(id, s) { s.dom.text_content(id as usize) } else { String::new() }))
        }
        22 => {
            let (id, v) = (num(a, 1, ctx)?, text(a, 2, ctx)?);
            st(|s| -> JsResult<()> {
                if valid(id, s) && is_container(&s.dom, id as usize) {
                    let old = std::mem::take(&mut s.dom.nodes[id as usize].children);
                    for o in old {
                        s.dom.nodes[o].parent = None;
                    }
                    if !v.is_empty() {
                        let t = new_node(s, NodeKind::Text(v))?;
                        insert(&mut s.dom, id as usize, t, None);
                    }
                }
                Ok(())
            })?;
            JsValue::undefined()
        }
        23 => {
            let (level, msg) = (text(a, 1, ctx)?, text(a, 2, ctx)?);
            st(|s| {
                if s.log.console.len() < MAX_LOG_ENTRIES {
                    s.log.console.push((level, msg.chars().take(4000).collect()));
                }
            });
            JsValue::undefined()
        }
        24 => {
            let msg = text(a, 1, ctx)?;
            st(|s| {
                if s.log.errors.len() < MAX_LOG_ENTRIES {
                    s.log.errors.push(msg.chars().take(2000).collect());
                }
            });
            JsValue::undefined()
        }
        25 => {
            let name = text(a, 1, ctx)?;
            JsValue::from(st(|s| {
                // Document order = tree order; walk from the document root.
                fn find(dom: &Dom, id: NodeId, name: &str) -> Option<NodeId> {
                    for &c in &dom.nodes[id].children {
                        if dom.attr(c, "id") == Some(name) {
                            return Some(c);
                        }
                        if let Some(f) = find(dom, c, name) {
                            return Some(f);
                        }
                    }
                    None
                }
                find(&s.dom, 0, &name).map_or(-1, |i| i as i32)
            }))
        }
        _ => JsValue::undefined(),
    })
}

// Sumi script prelude: a small DOM, events, timers and window globals written over the native `__n` primitives
// (see src/script.rs). Written from the DOM / HTML specifications. Layout has not run, so geometry is zero.
(function (g) {
'use strict';
const N = __n;
delete g.__n;
const env = g.__env; delete g.__env;
const def = (o, n, v) => Object.defineProperty(o, n, { value: v, writable: true, configurable: true, enumerable: false });
const mix = (proto, src) => {
  const d = Object.getOwnPropertyDescriptors(src);
  for (const k of Object.keys(d)) d[k].enumerable = false;
  Object.defineProperties(proto, d);
};
const SVG_NS = 'http://www.w3.org/2000/svg', HTML_NS = 'http://www.w3.org/1999/xhtml';
const fmt = (v) => {
  if (typeof v === 'string') return v;
  if (v === undefined) return 'undefined';
  if (typeof v === 'function') return 'function ' + (v.name || '') + '() {}';
  if (v instanceof Error) return String(v);
  if (v && typeof v === 'object') { try { return JSON.stringify(v); } catch (e) { return String(v); } }
  return String(v);
};
const report = (e) => N(24, e instanceof Error ? String(e) : 'Uncaught ' + fmt(e));

class DOMException extends Error {
  constructor(message, name) { super(message); this.name = name || 'Error'; }
}

// ---- events ----------------------------------------------------------------------------------------------
class Event {
  constructor(type, init) {
    init = init || {};
    this.type = String(type); this.bubbles = !!init.bubbles; this.cancelable = !!init.cancelable;
    this.defaultPrevented = false; this.target = null; this.currentTarget = null; this.timeStamp = 0;
  }
  preventDefault() { if (this.cancelable) this.defaultPrevented = true; }
  stopPropagation() { def(this, '__stop', true); }
  stopImmediatePropagation() { def(this, '__stop', true); def(this, '__stopNow', true); }
}
class CustomEvent extends Event {
  constructor(type, init) { super(type, init); this.detail = init && init.detail !== undefined ? init.detail : null; }
}
function invoke(cur, ev) {
  ev.currentTarget = cur;
  const list = cur.__l && cur.__l[ev.type];
  const h = cur['on' + ev.type];
  const calls = [];
  if (typeof h === 'function') calls.push({ fn: h });
  if (list) for (const l of list.slice()) calls.push(l);
  for (const l of calls) {
    if (l.removed) continue;
    if (l.once && list) { l.removed = true; const i = list.indexOf(l); if (i >= 0) list.splice(i, 1); }
    try {
      if (typeof l.fn === 'function') l.fn.call(cur, ev); else if (l.fn && typeof l.fn.handleEvent === 'function') l.fn.handleEvent(ev);
    } catch (e) { report(e); }
    if (ev.__stopNow) break;
  }
}
class EventTarget {
  addEventListener(type, fn, opts) {
    if (!fn) return;
    if (!this.__l) def(this, '__l', {});
    const once = typeof opts === 'object' && opts !== null && !!opts.once;
    const list = this.__l[type] || (this.__l[type] = []);
    if (list.some((l) => l.fn === fn)) return;
    list.push({ fn, once });
  }
  removeEventListener(type, fn) {
    const list = this.__l && this.__l[type];
    if (!list) return;
    const i = list.findIndex((l) => l.fn === fn);
    if (i >= 0) { list[i].removed = true; list.splice(i, 1); }
  }
  dispatchEvent(ev) {
    ev.target = this;
    const path = [this];
    if (ev.bubbles) {
      let n = this.__id !== undefined ? this.parentNode : null;
      while (n) { path.push(n); n = n.parentNode; }
      if (path[path.length - 1] === document) path.push(g);
    }
    for (const cur of path) { invoke(cur, ev); if (ev.__stop) break; }
    ev.currentTarget = null;
    return !ev.defaultPrevented;
  }
}

// ---- wrappers --------------------------------------------------------------------------------------------
const wrappers = new Map();
const comments = new Map();   // node id -> comment data (comments are empty text nodes underneath)
const namespaces = new Map(); // node id -> namespace URI for createElementNS
let document = null;
const wrap = (id) => {
  if (id === undefined || id < 0) return null;
  let w = wrappers.get(id);
  if (w) return w;
  const k = N(4, id);
  let C;
  if (k === 1) {
    let a = id, svg = false;
    while (a > 0) { if (namespaces.get(a) === SVG_NS || N(5, a) === 'svg') { svg = true; break; } a = N(6, a); }
    C = svg ? SVGElement : HTMLElement;
  }
  else if (k === 3) C = comments.has(id) ? Comment : Text;
  else if (k === 9) C = Document; else C = DocumentFragment;
  w = Object.create(C.prototype);
  def(w, '__id', id);
  wrappers.set(id, w);
  return w;
};
const idOf = (n, what) => {
  if (!n || typeof n !== 'object' || n.__id === undefined) throw new TypeError("Failed to execute '" + what + "': parameter is not of type 'Node'.");
  return n.__id;
};
const toNode = (x) => (x && typeof x === 'object' && x.__id !== undefined) ? x : document.createTextNode(String(x));
const toFragment = (list) => {
  if (list.length === 1) return toNode(list[0]);
  const f = document.createDocumentFragment();
  for (const x of list) f.appendChild(toNode(x));
  return f;
};
const withItem = (arr) => { def(arr, 'item', function (i) { return this[i] || null; }); return arr; };
const kebab = (k) => {
  if (k === 'cssFloat') return 'float';
  if (k.startsWith('--')) return k;
  return k.replace(/^(webkit|moz|ms)(?=[A-Z])/, (m) => '-' + m).replace(/[A-Z]/g, (m) => '-' + m.toLowerCase());
};
const camel = (k) => k.replace(/-([a-z])/g, (_, c) => c.toUpperCase());

class Node extends EventTarget {
  get nodeType() { const id = this.__id; return comments.has(id) ? 8 : N(4, id); }
  get nodeName() {
    const t = this.nodeType;
    return t === 1 ? this.tagName : t === 3 ? '#text' : t === 8 ? '#comment' : t === 9 ? '#document' : '#document-fragment';
  }
  get parentNode() { return wrap(N(6, this.__id)); }
  get parentElement() { const p = this.parentNode; return p && p.nodeType === 1 ? p : null; }
  get ownerDocument() { return this.nodeType === 9 ? null : document; }
  get isConnected() { let id = this.__id; while (id >= 0) { if (id === 0) return true; id = N(6, id); } return false; }
  get childNodes() { return withItem(N(7, this.__id).map(wrap)); }
  get firstChild() { return wrap(N(7, this.__id)[0]); }
  get lastChild() { const c = N(7, this.__id); return wrap(c[c.length - 1]); }
  get nextSibling() { const p = N(6, this.__id); if (p < 0) return null; const c = N(7, p); return wrap(c[c.indexOf(this.__id) + 1]); }
  get previousSibling() { const p = N(6, this.__id); if (p < 0) return null; const c = N(7, p); const i = c.indexOf(this.__id); return i > 0 ? wrap(c[i - 1]) : null; }
  hasChildNodes() { return N(7, this.__id).length > 0; }
  getRootNode() { let n = this; while (n.parentNode) n = n.parentNode; return n; }
  contains(o) { if (!o || o.__id === undefined) return false; let id = o.__id; while (id >= 0) { if (id === this.__id) return true; id = N(6, id); } return false; }
  insertBefore(child, ref) {
    const c = idOf(child, 'insertBefore');
    let r = -1;
    if (ref) { r = idOf(ref, 'insertBefore'); if (N(6, r) !== this.__id) throw new DOMException('The node before which the new node is to be inserted is not a child of this node.', 'NotFoundError'); }
    if (!N(8, this.__id, c, r)) throw new DOMException('The new child element contains the parent.', 'HierarchyRequestError');
    return child;
  }
  appendChild(child) { return this.insertBefore(child, null); }
  removeChild(child) {
    const c = idOf(child, 'removeChild');
    if (N(6, c) !== this.__id) throw new DOMException('The node to be removed is not a child of this node.', 'NotFoundError');
    N(9, c); return child;
  }
  replaceChild(n, old) { this.insertBefore(n, old); if (n !== old) this.removeChild(old); return old; }
  cloneNode(deep) {
    const id = this.__id, nid = N(20, id, deep ? 1 : 0);
    const copy = (a, b) => {
      if (comments.has(a)) comments.set(b, comments.get(a));
      if (namespaces.has(a)) namespaces.set(b, namespaces.get(a));
      const ca = N(7, a), cb = N(7, b);
      for (let i = 0; i < ca.length; i++) copy(ca[i], cb[i]);
    };
    copy(id, nid);
    return wrap(nid);
  }
  get textContent() {
    const t = this.nodeType;
    if (t === 9) return null;
    if (t === 8) return comments.get(this.__id);
    return N(21, this.__id);
  }
  set textContent(v) {
    const t = this.nodeType;
    if (t === 8) comments.set(this.__id, String(v)); else if (t === 3) N(15, this.__id, v == null ? '' : String(v)); else if (t !== 9) N(22, this.__id, v == null ? '' : String(v));
  }
  get nodeValue() { const t = this.nodeType; return t === 3 || t === 8 ? this.textContent : null; }
  set nodeValue(v) { const t = this.nodeType; if (t === 3 || t === 8) this.textContent = v; }
  normalize() {}
  isEqualNode(o) { return !!o && this.nodeType === o.nodeType && this.cloneNode(true).textContent === o.cloneNode(true).textContent && (this.nodeType !== 1 || this.outerHTML === o.outerHTML); }
  isSameNode(o) { return this === o; }
  // ChildNode
  remove() { const p = N(6, this.__id); if (p >= 0) N(9, this.__id); }
  before(...x) { const p = this.parentNode; if (p) p.insertBefore(toFragment(x), this); }
  after(...x) { const p = this.parentNode; if (p) p.insertBefore(toFragment(x), this.nextSibling); }
  replaceWith(...x) { const p = this.parentNode; if (p) { const f = toFragment(x); p.insertBefore(f, this); if (f !== this) N(9, this.__id); } }
}
Node.ELEMENT_NODE = 1; Node.TEXT_NODE = 3; Node.COMMENT_NODE = 8; Node.DOCUMENT_NODE = 9; Node.DOCUMENT_FRAGMENT_NODE = 11;

class CharacterData extends Node {
  get data() { return this.textContent; }
  set data(v) { this.textContent = v; }
  get length() { return this.textContent.length; }
  get wholeText() { return this.textContent; }
}
class Text extends CharacterData {}
class Comment extends CharacterData {}

// ParentNode mixin (Element, Document, DocumentFragment)
const ParentNode = {
  get children() { return withItem(N(7, this.__id).filter((i) => N(4, i) === 1).map(wrap)); },
  get childElementCount() { return N(7, this.__id).filter((i) => N(4, i) === 1).length; },
  get firstElementChild() { const c = N(7, this.__id).filter((i) => N(4, i) === 1); return wrap(c[0]); },
  get lastElementChild() { const c = N(7, this.__id).filter((i) => N(4, i) === 1); return wrap(c[c.length - 1]); },
  append(...x) { for (const n of x) this.appendChild(toNode(n)); },
  prepend(...x) { if (x.length) this.insertBefore(toFragment(x), this.firstChild); },
  replaceChildren(...x) { for (const c of N(7, this.__id)) N(9, c); for (const n of x) this.appendChild(toNode(n)); },
  querySelector(s) { const r = N(19, this.__id, s, 1); return r.length ? wrap(r[0]) : null; },
  querySelectorAll(s) { return withItem(N(19, this.__id, s, 0).map(wrap)); },
  getElementsByTagName(t) { return withItem(t === '*' ? N(19, this.__id, '*', 0).map(wrap) : N(19, this.__id, String(t).toLowerCase(), 0).map(wrap)); },
  getElementsByClassName(c) {
    const names = String(c).split(/\s+/).filter(Boolean);
    if (!names.length) return withItem([]);
    return withItem(N(19, this.__id, names.map((n) => '.' + CSS.escape(n)).join(''), 0).map(wrap));
  },
};
const CSS = { escape: (s) => String(s).replace(/[^a-zA-Z0-9_\u00a0-\uffff-]/g, (c) => '\\' + c), supports: () => false };

// ---- style, classList, dataset, attributes ------------------------------------------------------------------
const parseDecls = (s) => {
  const out = []; let cur = '', depth = 0, q = null;
  const push = () => {
    const i = cur.indexOf(':');
    if (i > 0) { const n = cur.slice(0, i).trim(), v = cur.slice(i + 1).trim(); if (n) out.push([n.startsWith('--') ? n : n.toLowerCase(), v]); }
    cur = '';
  };
  for (const ch of String(s)) {
    if (q) { if (ch === q) q = null; cur += ch; continue; }
    if (ch === '"' || ch === "'") { q = ch; cur += ch; continue; }
    if (ch === '(') depth++; else if (ch === ')') depth--;
    if (ch === ';' && depth <= 0) { push(); continue; }
    cur += ch;
  }
  push();
  return out;
};
class CSSStyleDeclaration {
  constructor(el) { def(this, '__el', el); }
  __list() { return parseDecls(this.__el.getAttribute('style') || ''); }
  __save(list) { if (list.length) this.__el.setAttribute('style', list.map(([n, v]) => n + ': ' + v + ';').join(' ')); else this.__el.removeAttribute('style'); }
  get cssText() { return this.__list().map(([n, v]) => n + ': ' + v + ';').join(' '); }
  set cssText(v) { if (String(v).trim()) this.__el.setAttribute('style', String(v)); else this.__el.removeAttribute('style'); }
  get length() { return this.__list().length; }
  item(i) { const l = this.__list(); return l[i] ? l[i][0] : ''; }
  getPropertyValue(p) { p = String(p); if (!p.startsWith('--')) p = p.toLowerCase(); const e = this.__list().find((d) => d[0] === p); return e ? e[1].replace(/\s*!important$/, '') : ''; }
  getPropertyPriority(p) { const e = this.__list().find((d) => d[0] === String(p).toLowerCase()); return e && /!important$/.test(e[1]) ? 'important' : ''; }
  setProperty(p, v, prio) {
    p = String(p); if (!p.startsWith('--')) p = p.toLowerCase();
    v = v == null ? '' : String(v).trim();
    if (v === '') { this.removeProperty(p); return; }
    if (prio === 'important' && !/!important$/.test(v)) v += ' !important';
    const l = this.__list(), i = l.findIndex((d) => d[0] === p);
    if (i >= 0) l[i][1] = v; else l.push([p, v]);
    this.__save(l);
  }
  removeProperty(p) { p = String(p); if (!p.startsWith('--')) p = p.toLowerCase(); const l = this.__list(), i = l.findIndex((d) => d[0] === p); const old = i >= 0 ? l[i][1] : ''; if (i >= 0) { l.splice(i, 1); this.__save(l); } return old; }
}
const styleProxy = (el) => new Proxy(new CSSStyleDeclaration(el), {
  get(t, k, r) { if (typeof k !== 'string' || k in t) return Reflect.get(t, k, t); if (/^\d+$/.test(k)) return t.item(+k); return t.getPropertyValue(kebab(k)); },
  set(t, k, v) { if (typeof k !== 'string') return true; if (k === 'cssText') { t.cssText = v; return true; } t.setProperty(kebab(k), v); return true; },
  has(t, k) { return k in t; },
});
class DOMTokenList {
  constructor(el) { def(this, '__el', el); }
  __t() { return (this.__el.getAttribute('class') || '').split(/\s+/).filter(Boolean); }
  __s(t) { this.__el.setAttribute('class', t.join(' ')); }
  get length() { return this.__t().length; }
  get value() { return this.__el.getAttribute('class') || ''; }
  set value(v) { this.__el.setAttribute('class', v); }
  item(i) { return this.__t()[i] ?? null; }
  contains(t) { return this.__t().includes(String(t)); }
  add(...a) { const t = this.__t(); for (const x of a) { if (/\s/.test(x) || x === '') throw new DOMException('The token provided contains whitespace or is empty.', 'InvalidCharacterError'); if (!t.includes(String(x))) t.push(String(x)); } this.__s(t); }
  remove(...a) { this.__s(this.__t().filter((x) => !a.map(String).includes(x))); }
  toggle(x, force) {
    x = String(x); const has = this.contains(x);
    if (force === undefined ? has : !force) { this.remove(x); return false; }
    this.add(x); return true;
  }
  replace(a, b) { const t = this.__t(), i = t.indexOf(String(a)); if (i < 0) return false; t[i] = String(b); this.__s([...new Set(t)]); return true; }
  supports() { return true; }
  forEach(f, th) { this.__t().forEach((x, i) => f.call(th, x, i, this)); }
  entries() { return this.__t().entries(); }
  keys() { return this.__t().keys(); }
  values() { return this.__t().values(); }
  [Symbol.iterator]() { return this.__t()[Symbol.iterator](); }
  toString() { return this.value; }
}
const datasetProxy = (el) => new Proxy({}, {
  get(t, k) { if (typeof k !== 'string') return undefined; const v = el.getAttribute('data-' + kebab(k)); return v === null ? undefined : v; },
  set(t, k, v) { el.setAttribute('data-' + kebab(String(k)), String(v)); return true; },
  deleteProperty(t, k) { el.removeAttribute('data-' + kebab(String(k))); return true; },
  has(t, k) { return typeof k === 'string' && el.hasAttribute('data-' + kebab(k)); },
  ownKeys() { return N(13, el.__id).filter((n) => n.startsWith('data-')).map((n) => camel(n.slice(5))); },
  getOwnPropertyDescriptor(t, k) { const v = typeof k === 'string' ? el.getAttribute('data-' + kebab(k)) : null; return v === null ? undefined : { value: v, writable: true, enumerable: true, configurable: true }; },
});
class Attr {
  constructor(el, name, value) { this.name = name; this.nodeName = name; this.value = value; this.nodeValue = value; this.ownerElement = el; this.specified = true; this.localName = name; }
}

// ---- Element ------------------------------------------------------------------------------------------------
const stores = new Map();
const store = (el, key, make) => { let m = stores.get(el.__id); if (!m) stores.set(el.__id, m = {}); return m[key] || (m[key] = make(el)); };
const zeroRect = () => ({ x: 0, y: 0, width: 0, height: 0, top: 0, left: 0, right: 0, bottom: 0, toJSON() { return this; } });
class Element extends Node {
  get tagName() { const t = N(5, this.__id); return (namespaces.get(this.__id) === SVG_NS || this.__isSvg) ? t : t.toUpperCase(); }
  get localName() { return N(5, this.__id); }
  get namespaceURI() { return namespaces.get(this.__id) || (this.__isSvg ? SVG_NS : HTML_NS); }
  get prefix() { return null; }
  get id() { return this.getAttribute('id') || ''; }
  set id(v) { this.setAttribute('id', v); }
  get className() { return this.getAttribute('class') || ''; }
  set className(v) { this.setAttribute('class', v); }
  get classList() { return store(this, 'cl', (e) => new DOMTokenList(e)); }
  set classList(v) { this.setAttribute('class', String(v)); }
  get style() { return store(this, 'st', styleProxy); }
  set style(v) { this.setAttribute('style', String(v)); }
  get dataset() { return store(this, 'ds', datasetProxy); }
  get attributes() {
    const names = N(13, this.__id);
    const arr = names.map((n) => new Attr(this, n, N(10, this.__id, n)));
    def(arr, 'getNamedItem', (n) => arr.find((a) => a.name === String(n).toLowerCase()) || null);
    def(arr, 'item', (i) => arr[i] || null);
    return arr;
  }
  getAttribute(n) { const v = N(10, this.__id, String(n).toLowerCase()); return v === undefined ? null : v; }
  setAttribute(n, v) { N(11, this.__id, String(n).toLowerCase(), String(v)); }
  setAttributeNS(ns, n, v) { this.setAttribute(String(n).replace(/^[a-z]+:(?=xlink|href)/i, 'xlink:'), v); }
  getAttributeNS(ns, n) { return this.getAttribute(n); }
  removeAttribute(n) { N(12, this.__id, String(n).toLowerCase()); }
  hasAttribute(n) { return N(10, this.__id, String(n).toLowerCase()) !== undefined; }
  hasAttributes() { return N(13, this.__id).length > 0; }
  getAttributeNames() { return N(13, this.__id); }
  toggleAttribute(n, force) {
    const has = this.hasAttribute(n);
    if (force === undefined ? has : !force) { this.removeAttribute(n); return false; }
    if (!has) this.setAttribute(n, ''); return true;
  }
  get innerHTML() { return N(17, this.__id, 0); }
  set innerHTML(h) {
    const f = N(16, String(h));
    for (const c of N(7, this.__id)) N(9, c);
    N(8, this.__id, f, -1);
  }
  get outerHTML() { return N(17, this.__id, 1); }
  set outerHTML(h) { const p = this.parentNode; if (!p) return; const f = N(16, String(h)); N(8, p.__id, f, this.__id); N(9, this.__id); }
  get innerText() { return this.textContent; }
  set innerText(v) { this.textContent = v; }
  insertAdjacentHTML(pos, h) {
    const f = wrap(N(16, String(h))), p = this.parentNode;
    switch (String(pos).toLowerCase()) {
      case 'beforebegin': if (p) p.insertBefore(f, this); break;
      case 'afterbegin': this.insertBefore(f, this.firstChild); break;
      case 'beforeend': this.appendChild(f); break;
      case 'afterend': if (p) p.insertBefore(f, this.nextSibling); break;
      default: throw new DOMException('The value provided is not one of the valid positions.', 'SyntaxError');
    }
  }
  insertAdjacentText(pos, t) { this.insertAdjacentElement(pos, document.createTextNode(t)); }
  insertAdjacentElement(pos, el) {
    const p = this.parentNode;
    switch (String(pos).toLowerCase()) {
      case 'beforebegin': if (!p) return null; p.insertBefore(el, this); break;
      case 'afterbegin': this.insertBefore(el, this.firstChild); break;
      case 'beforeend': this.appendChild(el); break;
      case 'afterend': if (!p) return null; p.insertBefore(el, this.nextSibling); break;
      default: throw new DOMException('The value provided is not one of the valid positions.', 'SyntaxError');
    }
    return el;
  }
  matches(s) { return N(18, this.__id, s); }
  webkitMatchesSelector(s) { return this.matches(s); }
  closest(s) { let n = this; while (n && n.nodeType === 1) { if (n.matches(s)) return n; n = n.parentElement; } return null; }
  get nextElementSibling() { let n = this.nextSibling; while (n && n.nodeType !== 1) n = n.nextSibling; return n; }
  get previousElementSibling() { let n = this.previousSibling; while (n && n.nodeType !== 1) n = n.previousSibling; return n; }
  // Layout has not run when scripts execute, so geometry is always zero.
  getBoundingClientRect() { return zeroRect(); }
  getClientRects() { return withItem([]); }
  get offsetWidth() { return 0; } get offsetHeight() { return 0; } get offsetTop() { return 0; } get offsetLeft() { return 0; }
  get clientWidth() { return 0; } get clientHeight() { return 0; } get clientTop() { return 0; } get clientLeft() { return 0; }
  get scrollWidth() { return 0; } get scrollHeight() { return 0; } get scrollTop() { return 0; } set scrollTop(v) {} get scrollLeft() { return 0; } set scrollLeft(v) {}
  get offsetParent() { return null; }
  focus() {} blur() {} click() { this.dispatchEvent(new Event('click', { bubbles: true, cancelable: true })); }
  scrollIntoView() {} scrollTo() {} scroll() {}
  attachShadow() { throw new DOMException('Shadow DOM is not supported.', 'NotSupportedError'); }
  animate() { return { cancel() {}, finish() {}, play() {}, pause() {}, finished: Promise.resolve() }; }
  getAnimations() { return []; }
  dispatchEvent(ev) { return super.dispatchEvent(ev); }
}
mix(Element.prototype, ParentNode);
class HTMLElement extends Element {
  get hidden() { return this.hasAttribute('hidden'); }
  set hidden(v) { if (v) this.setAttribute('hidden', ''); else this.removeAttribute('hidden'); }
  get title() { return this.getAttribute('title') || ''; } set title(v) { this.setAttribute('title', v); }
  get lang() { return this.getAttribute('lang') || ''; } set lang(v) { this.setAttribute('lang', v); }
  get dir() { return this.getAttribute('dir') || ''; } set dir(v) { this.setAttribute('dir', v); }
}
class SVGElement extends Element {
  get __isSvg() { return true; }
  get ownerSVGElement() { let n = this.parentElement; while (n && n.localName !== 'svg') n = n.parentElement; return n; }
  getBBox() { return zeroRect(); }
  getTotalLength() { return 0; }
}
// Reflected attributes (string, boolean, numeric).
const reflect = (proto, prop, attr, kind) => {
  Object.defineProperty(proto, prop, {
    configurable: true, enumerable: false,
    get() {
      const v = this.getAttribute(attr);
      if (kind === 'bool') return v !== null;
      if (kind === 'num') { const n = parseFloat(v); return isFinite(n) ? n : 0; }
      if (prop === 'value' && v === null && this.localName === 'textarea') return this.textContent;
      return v === null ? '' : v;
    },
    set(x) {
      if (kind === 'bool') { if (x) this.setAttribute(attr, ''); else this.removeAttribute(attr); } else this.setAttribute(attr, x);
    },
  });
};
for (const [p, a, k] of [['src', 'src'], ['href', 'href'], ['alt', 'alt'], ['type', 'type'], ['name', 'name'], ['value', 'value'], ['placeholder', 'placeholder'],
  ['rel', 'rel'], ['target', 'target'], ['htmlFor', 'for'], ['width', 'width', 'num'], ['height', 'height', 'num'], ['checked', 'checked', 'bool'],
  ['disabled', 'disabled', 'bool'], ['selected', 'selected', 'bool'], ['readOnly', 'readonly', 'bool'], ['required', 'required', 'bool'],
  ['multiple', 'multiple', 'bool'], ['open', 'open', 'bool']]) reflect(HTMLElement.prototype, p, a, k);
for (const [p, a] of [['href', 'href'], ['width', 'width'], ['height', 'height']]) { if (p === 'href') reflect(SVGElement.prototype, p, a); }

// ---- Document ----------------------------------------------------------------------------------------------
class DocumentFragment extends Node {}
mix(DocumentFragment.prototype, ParentNode);
const validTag = (t) => /^[A-Za-z_:][-A-Za-z0-9_:.]*$/.test(t);
const topEl = (tag) => N(7, 0).find((i) => N(4, i) === 1 && N(5, i) === tag);
const firstEl = (parent, tag) => N(7, parent).find((i) => N(4, i) === 1 && N(5, i) === tag);
// Pages without <html>/<body> (HTML fragments) get them synthesised on first use, wrapping the existing content.
function ensureHtml() {
  let h = topEl('html');
  if (h === undefined) {
    h = N(1, 'html');
    for (const c of N(7, 0)) N(8, h, c, -1);
    N(8, 0, h, -1);
  }
  return h;
}
function ensureBody() {
  const h = ensureHtml();
  let b = firstEl(h, 'body');
  if (b === undefined) {
    b = N(1, 'body');
    for (const c of N(7, h)) if (N(5, c) !== 'head') N(8, b, c, -1);
    N(8, h, b, -1);
  }
  return b;
}
function ensureHead() {
  const h = ensureHtml();
  let hd = firstEl(h, 'head');
  if (hd === undefined) { hd = N(1, 'head'); N(8, h, hd, N(7, h)[0] ?? -1); }
  return hd;
}
class Document extends Node {
  get documentElement() { return wrap(ensureHtml()); }
  get body() { return wrap(ensureBody()); }
  get head() { return wrap(ensureHead()); }
  get title() { const r = N(19, 0, 'title', 1); return r.length ? N(21, r[0]).trim().replace(/\s+/g, ' ') : ''; }
  set title(v) { const r = N(19, 0, 'title', 1); let t; if (r.length) t = wrap(r[0]); else { t = this.createElement('title'); this.head.appendChild(t); } t.textContent = v; }
  get readyState() { return state; }
  get currentScript() { return curScript < 0 ? null : wrap(curScript); }
  get defaultView() { return g; }
  get activeElement() { return this.body; }
  get cookie() { return ''; } set cookie(v) {}
  get referrer() { return ''; } get URL() { return 'about:blank'; } get documentURI() { return 'about:blank'; } get characterSet() { return 'UTF-8'; } get contentType() { return 'text/html'; }
  get compatMode() { return 'CSS1Compat'; } get hidden() { return false; } get visibilityState() { return 'visible'; }
  get fonts() { return { ready: Promise.resolve(), load: () => Promise.resolve([]), check: () => true }; }
  hasFocus() { return true; }
  createElement(tag) {
    tag = String(tag);
    if (!validTag(tag)) throw new DOMException("The tag name provided ('" + tag + "') is not a valid name.", 'InvalidCharacterError');
    return wrap(N(1, tag));
  }
  createElementNS(ns, qname) {
    qname = String(qname); if (!validTag(qname)) throw new DOMException("The tag name provided ('" + qname + "') is not a valid name.", 'InvalidCharacterError');
    const id = N(1, qname.replace(/^[^:]*:/, ''));
    if (ns) namespaces.set(id, String(ns));
    return wrap(id);
  }
  createTextNode(t) { return wrap(N(2, String(t))); }
  createComment(t) { const id = N(2, ''); comments.set(id, String(t)); return wrap(id); }
  createDocumentFragment() { return wrap(N(3)); }
  createEvent() { return new Event(''); }
  importNode(n, deep) { return n.cloneNode(!!deep); }
  adoptNode(n) { return n; }
  getElementById(id) { return wrap(N(25, String(id))); }
  getElementsByName(n) { return withItem(N(19, 0, '[name="' + String(n).replace(/"/g, '\\"') + '"]', 0).map(wrap)); }
  write(...h) {
    const f = wrap(N(16, h.map(String).join('')));
    const cs = this.currentScript;
    if (cs && cs.parentNode) cs.parentNode.insertBefore(f, cs.nextSibling); else this.body.appendChild(f);
  }
  writeln(...h) { this.write(...h, '\n'); }
  open() {} close() {}
  createRange() { return { selectNodeContents() {}, setStart() {}, setEnd() {}, createContextualFragment: (h) => wrap(N(16, String(h))), getBoundingClientRect: zeroRect }; }
  elementFromPoint() { return null; } elementsFromPoint() { return []; }
}
mix(Document.prototype, ParentNode);
// Document.children etc. use the document node itself.
let state = 'loading', curScript = -1;
document = wrap(0);
def(document, 'location', undefined);

// ---- timers (virtual clock) ----------------------------------------------------------------------------------
let now = 0, order = 0, tid = 0;
const timers = new Map();
const addTimer = (fn, ms, args, interval) => {
  if (typeof fn !== 'function') return 0; // string callbacks are never evaluated
  if (timers.size >= 5000) return 0;
  ms = Number(ms); if (!(ms >= 0)) ms = 0;
  const id = ++tid;
  timers.set(id, { id, t: now + ms, o: order++, fn, args, ms, interval });
  return id;
};
g.setTimeout = (fn, ms, ...a) => addTimer(fn, ms, a, false);
g.setInterval = (fn, ms, ...a) => addTimer(fn, Math.max(1, Number(ms) || 0), a, true);
g.clearTimeout = g.clearInterval = (id) => { timers.delete(id); };
g.requestAnimationFrame = (fn) => { const t = Math.ceil((now + 1) / 16) * 16; return addTimer((...a) => fn(now), t - now, [], false); };
g.cancelAnimationFrame = g.clearTimeout;
g.requestIdleCallback = (fn) => addTimer(() => fn({ didTimeout: false, timeRemaining: () => 50 }), 1, [], false);
g.cancelIdleCallback = g.clearTimeout;
g.queueMicrotask = (fn) => { Promise.resolve().then(() => { try { fn(); } catch (e) { report(e); } }); };
def(g, '__tick', (limit) => {
  let best = null;
  for (const t of timers.values()) if (!best || t.t < best.t || (t.t === best.t && t.o < best.o)) best = t;
  if (!best || best.t > limit) return false;
  now = Math.max(now, best.t);
  if (best.interval) { best.t = now + best.ms; best.o = order++; } else timers.delete(best.id);
  try { best.fn(...best.args); } catch (e) { report(e); }
  return true;
});
const events = { dcl: false, load: false };
def(g, '__setCur', (id) => { curScript = id; });
def(g, '__phase', (p) => {
  if (p === 'interactive') {
    state = 'interactive'; document.dispatchEvent(new Event('readystatechange'));
    document.dispatchEvent(new Event('DOMContentLoaded', { bubbles: true }));
  } else {
    state = 'complete'; document.dispatchEvent(new Event('readystatechange'));
    g.dispatchEvent(new Event('load'));
  }
});

// ---- window ---------------------------------------------------------------------------------------------------
const lvl = (name) => (...a) => N(23, name, a.map(fmt).join(' '));
g.console = { log: lvl('log'), info: lvl('info'), debug: lvl('debug'), warn: lvl('warn'), error: lvl('error'), trace: lvl('log'),
  assert: (c, ...a) => { if (!c) N(23, 'error', 'Assertion failed: ' + a.map(fmt).join(' ')); },
  dir: lvl('log'), table: lvl('log'), group() {}, groupEnd() {}, groupCollapsed() {}, time() {}, timeEnd() {}, timeLog() {}, count() {}, clear() {} };
g.window = g.self = g.top = g.parent = g.frames = g.globalThis = g;
g.document = document;
def(document, 'location', undefined);
const noop = () => {};
g.innerWidth = env.w; g.innerHeight = env.h; g.outerWidth = env.w; g.outerHeight = env.h; g.devicePixelRatio = env.dpr;
g.scrollX = g.scrollY = g.pageXOffset = g.pageYOffset = 0;
g.screen = { width: env.w, height: env.h, availWidth: env.w, availHeight: env.h, colorDepth: 24, pixelDepth: 24 };
g.scrollTo = g.scroll = g.scrollBy = g.focus = g.blur = g.alert = g.print = g.close = g.stop = noop;
g.open = () => null; g.confirm = () => false; g.prompt = () => null;
g.getComputedStyle = (el) => el.style;
g.matchMedia = (q) => {
  q = String(q);
  let m = true;
  for (const c of q.match(/\(([^)]*)\)/g) || []) {
    const mm = /\(\s*(min|max)-width\s*:\s*([\d.]+)px\s*\)/.exec(c);
    if (mm) { m = m && (mm[1] === 'min' ? env.w >= +mm[2] : env.w <= +mm[2]); continue; }
    m = m && /prefers-color-scheme\s*:\s*light/.test(c);
  }
  return { matches: m, media: q, addListener: noop, removeListener: noop, addEventListener: noop, removeEventListener: noop };
};
g.location = { href: 'about:blank', origin: 'null', protocol: 'about:', host: '', hostname: '', port: '', pathname: 'blank', search: '', hash: '',
  assign: noop, replace: noop, reload: noop, toString() { return 'about:blank'; } };
def(document, 'location', g.location);
g.history = { length: 1, state: null, pushState: noop, replaceState: noop, back: noop, forward: noop, go: noop };
g.navigator = { userAgent: 'Sumi', language: 'en-US', languages: ['en-US'], platform: 'Sumi', onLine: false, cookieEnabled: false, hardwareConcurrency: 1 };
g.performance = { now: () => now, timeOrigin: 0, mark: noop, measure: noop };
g.reportError = report;
class Storage {
  constructor() { def(this, '__d', new Map()); }
  get length() { return this.__d.size; }
  getItem(k) { const v = this.__d.get(String(k)); return v === undefined ? null : v; }
  setItem(k, v) { if (this.__d.size < 1000) this.__d.set(String(k), String(v)); }
  removeItem(k) { this.__d.delete(String(k)); }
  clear() { this.__d.clear(); }
  key(i) { return [...this.__d.keys()][i] ?? null; }
}
g.Storage = Storage; g.localStorage = new Storage(); g.sessionStorage = new Storage();
for (const n of ['MutationObserver', 'ResizeObserver', 'IntersectionObserver', 'PerformanceObserver']) {
  g[n] = class { constructor(cb) {} observe() {} unobserve() {} disconnect() {} takeRecords() { return []; } };
}
g.Image = function (w, h) { const i = document.createElement('img'); if (w !== undefined) i.setAttribute('width', w); if (h !== undefined) i.setAttribute('height', h); return i; };
g.CSS = CSS;
class URLSearchParams {
  constructor(init) {
    def(this, '__p', []);
    if (typeof init === 'string') {
      for (const part of init.replace(/^\?/, '').split('&')) if (part) { const i = part.indexOf('='); const d = (s) => decodeURIComponent(s.replace(/\+/g, ' ')); this.__p.push(i < 0 ? [d(part), ''] : [d(part.slice(0, i)), d(part.slice(i + 1))]); }
    } else if (init && typeof init === 'object') {
      for (const [k, v] of (typeof init[Symbol.iterator] === 'function' ? init : Object.entries(init))) this.__p.push([String(k), String(v)]);
    }
  }
  append(k, v) { this.__p.push([String(k), String(v)]); }
  delete(k) { const r = this.__p.filter((p) => p[0] !== k); this.__p.length = 0; this.__p.push(...r); }
  get(k) { const p = this.__p.find((x) => x[0] === k); return p ? p[1] : null; }
  getAll(k) { return this.__p.filter((x) => x[0] === k).map((x) => x[1]); }
  has(k) { return this.__p.some((x) => x[0] === k); }
  set(k, v) { const i = this.__p.findIndex((x) => x[0] === k); if (i < 0) this.append(k, v); else { this.__p[i][1] = String(v); this.delete2(k, i); } }
  delete2(k, keep) { const r = this.__p.filter((x, j) => x[0] !== k || j === keep); this.__p.length = 0; this.__p.push(...r); }
  sort() { this.__p.sort((a, b) => (a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : 0)); }
  forEach(f) { for (const [k, v] of this.__p) f(v, k, this); }
  keys() { return this.__p.map((x) => x[0])[Symbol.iterator](); }
  values() { return this.__p.map((x) => x[1])[Symbol.iterator](); }
  entries() { return this.__p.map((x) => [x[0], x[1]])[Symbol.iterator](); }
  [Symbol.iterator]() { return this.entries(); }
  toString() { return this.__p.map(([k, v]) => encodeURIComponent(k).replace(/%20/g, '+') + '=' + encodeURIComponent(v).replace(/%20/g, '+')).join('&'); }
}
g.URLSearchParams = URLSearchParams;
g.structuredClone = (v) => {
  const seen = new Map();
  const c = (x) => {
    if (x === null || typeof x !== 'object') { if (typeof x === 'function' || typeof x === 'symbol') throw new DOMException('could not be cloned.', 'DataCloneError'); return x; }
    if (seen.has(x)) return seen.get(x);
    let r;
    if (x instanceof Date) return new Date(x.getTime());
    if (x instanceof Map) { r = new Map(); seen.set(x, r); for (const [k, y] of x) r.set(c(k), c(y)); return r; }
    if (x instanceof Set) { r = new Set(); seen.set(x, r); for (const y of x) r.add(c(y)); return r; }
    r = Array.isArray(x) ? [] : {}; seen.set(x, r);
    for (const k of Object.keys(x)) r[k] = c(x[k]);
    return r;
  };
  return c(v);
};
// number formatting without Intl: en-US grouping and fraction options.
const nf = Number.prototype.toLocaleString;
Number.prototype.toLocaleString = function (loc, o) {
  o = o || {};
  const n = Number(this);
  if (!isFinite(n)) return String(n);
  let minF = o.minimumFractionDigits, maxF = o.maximumFractionDigits;
  if (o.style === 'currency') { if (minF === undefined) minF = 2; if (maxF === undefined) maxF = Math.max(2, minF); }
  if (o.style === 'percent') { if (minF === undefined) minF = 0; if (maxF === undefined) maxF = Math.max(0, minF); }
  if (minF === undefined) minF = 0;
  if (maxF === undefined) maxF = Math.max(3, minF);
  let v = o.style === 'percent' ? n * 100 : n;
  let s = Math.abs(v).toFixed(maxF);
  if (s.includes('.')) { let [i, f] = s.split('.'); while (f.length > minF && f.endsWith('0')) f = f.slice(0, -1); s = f ? i + '.' + f : i; }
  let [ip, fp] = s.split('.');
  if (o.useGrouping !== false) ip = ip.replace(/\B(?=(\d{3})+(?!\d))/g, ',');
  s = fp ? ip + '.' + fp : ip;
  if (o.style === 'currency') s = ({ USD: '$', EUR: '€', GBP: '£', JPY: '¥' }[o.currency] || (o.currency + '\u00a0')) + s;
  if (o.style === 'percent') s += '%';
  return (v < 0 ? '-' : '') + s;
};
const MONTHS = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'];
const DAYS = ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday'];
Date.prototype.toLocaleDateString = function (loc, o) {
  if (!o || !Object.keys(o).length) return (this.getMonth() + 1) + '/' + this.getDate() + '/' + this.getFullYear();
  const parts = [];
  const mo = o.month === 'long' ? MONTHS[this.getMonth()] : o.month === 'short' ? MONTHS[this.getMonth()].slice(0, 3) : o.month === '2-digit' ? String(this.getMonth() + 1).padStart(2, '0') : o.month ? String(this.getMonth() + 1) : '';
  const dd = o.day === '2-digit' ? String(this.getDate()).padStart(2, '0') : o.day ? String(this.getDate()) : '';
  const yy = o.year === '2-digit' ? String(this.getFullYear()).slice(-2) : o.year ? String(this.getFullYear()) : '';
  const wd = o.weekday === 'long' ? DAYS[this.getDay()] : o.weekday ? DAYS[this.getDay()].slice(0, 3) : '';
  if (o.month === 'long' || o.month === 'short') {
    let s = mo + (dd ? ' ' + dd : '');
    if (yy) s += (dd ? ', ' : ' ') + yy;
    return (wd ? wd + ', ' : '') + s;
  }
  return (wd ? wd + ', ' : '') + [mo, dd, yy].filter(Boolean).join('/');
};
// Memory guards for obviously hostile string growth.
const rep = String.prototype.repeat;
String.prototype.repeat = function (n) { if (this.length * n > 5e6) throw new RangeError('Invalid string length'); return rep.call(this, n); };
for (const m of ['padStart', 'padEnd']) { const o = String.prototype[m]; String.prototype[m] = function (n, f) { if (n > 5e6) throw new RangeError('Invalid string length'); return o.call(this, n, f); }; }

for (const [n, v] of Object.entries({ EventTarget, Event, CustomEvent, Node, Element, HTMLElement, SVGElement, Text, Comment, CharacterData, Document, DocumentFragment, DOMException, Attr, DOMTokenList, CSSStyleDeclaration })) def(g, n, v);
def(g, 'HTMLDivElement', HTMLElement); def(g, 'HTMLSpanElement', HTMLElement);
// window is itself an event target
for (const m of ['addEventListener', 'removeEventListener', 'dispatchEvent']) def(g, m, function (...a) { return EventTarget.prototype[m].apply(g, a); });
g.onerror = null;
})(globalThis);

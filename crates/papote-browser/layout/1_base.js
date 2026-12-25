(selector, maxExamples, summaryChars) => {
'use strict';
// browser.layout: display defects found from the page's boxes and styles. A heuristic: it sees
// no pixels. Part 1: the elements in scope, cached styles and boxes, visibility, selectors and
// the report. Parts 2 to 5 are the checks; part 6 answers.
const MAX_ELEMENTS = 6000;
const doc = document;
const html = doc.documentElement;
const vw = html.clientWidth;
const vh = html.clientHeight;
const scrollX = window.scrollX;
const scrollY = window.scrollY;

let scopes;
if (selector === null) {
  scopes = [html];
} else {
  try {
    scopes = Array.from(doc.querySelectorAll(selector));
  } catch (e) {
    return { invalid: true };
  }
  if (scopes.length === 0) return { missing: true };
}
const all = new Set();
let capped = false;
const addBounded = (el) => {
  if (all.has(el)) return true;
  if (all.size >= MAX_ELEMENTS) {
    capped = true;
    return false;
  }
  all.add(el);
  return true;
};
for (const scope of scopes) {
  if (!addBounded(scope)) break;
  let full = false;
  for (const el of scope.querySelectorAll('*')) {
    if (!addBounded(el)) {
      full = true;
      break;
    }
  }
  if (full) break;
}

const SKIP = new Set(['script', 'style', 'noscript', 'template', 'head', 'meta', 'link', 'title',
  'br', 'wbr', 'option', 'optgroup', 'source', 'track', 'col', 'colgroup', 'area', 'map']);
const SVG_NS = 'http://www.w3.org/2000/svg';
const isSvgPart = (el) => el.namespaceURI === SVG_NS && el.localName !== 'svg';
const REPLACED = new Set(['img', 'svg', 'video', 'canvas', 'input', 'select', 'textarea',
  'button', 'iframe', 'picture', 'object', 'embed']);
const INTERACTIVE_ROLES = new Set(['button', 'link', 'checkbox', 'radio', 'switch', 'tab',
  'menuitem', 'option', 'textbox', 'combobox', 'slider', 'searchbox', 'spinbutton']);

const styles = new Map();
const cs = (el) => {
  let s = styles.get(el);
  if (!s) {
    s = getComputedStyle(el);
    styles.set(el, s);
  }
  return s;
};
const rects = new Map();
const rectOf = (el) => {
  let r = rects.get(el);
  if (!r) {
    const b = el.getBoundingClientRect();
    r = { left: b.left, top: b.top, right: b.right, bottom: b.bottom, width: b.width, height: b.height };
    rects.set(el, r);
  }
  return r;
};

// Hidden by CSS: this element or an ancestor is display:none, visibility:hidden or transparent.
const hiddenMemo = new Map();
const cssHidden = (el) => {
  if (!el) return false;
  if (hiddenMemo.has(el)) return hiddenMemo.get(el);
  const s = cs(el);
  const hidden = s.display === 'none' || s.visibility === 'hidden' || s.visibility === 'collapse'
    || Number(s.opacity) === 0 || cssHidden(el.parentElement);
  hiddenMemo.set(el, hidden);
  return hidden;
};
// Whether the element has a box at all (display:none anywhere above gives none).
const rendered = (el) => el.getClientRects().length > 0 && !cssHidden(el);

// An aria-hidden subtree that sits outside the page is off-screen on purpose.
const docWidth = Math.max(vw, html.scrollWidth);
const offPage = (r) => r.right <= 0 || r.left >= docWidth || r.bottom + scrollY <= 0;
const parkedOnPurpose = (el, r) => el.closest('[aria-hidden="true"]') !== null && offPage(r);

// The screen-reader-only pattern: a box clipped away entirely, in the page but never seen.
const clippedAway = (s) => (s.position === 'absolute' || s.position === 'fixed')
  && ((s.clip !== 'auto' && /rect\(\s*0(px)?[ ,]+0(px)?[ ,]+0(px)?[ ,]+0(px)?\s*\)/.test(s.clip))
    || /^inset\(\s*(50%|100%)/.test(s.clipPath));
const visible = (el) => {
  if (cs(el).display === 'contents' || cssHidden(el) || clippedAway(cs(el))) return false;
  const r = rectOf(el);
  if (r.width < 2 || r.height < 2) return false;
  return !parkedOnPurpose(el, r);
};

const isInteractive = (el) => {
  const tag = el.localName;
  if (tag === 'a') return el.hasAttribute('href');
  if (tag === 'input') return el.type !== 'hidden';
  if (tag === 'button' || tag === 'select' || tag === 'textarea' || tag === 'summary') return true;
  const role = el.getAttribute('role');
  if (role && INTERACTIVE_ROLES.has(role)) return true;
  return el.hasAttribute('tabindex') && el.tabIndex >= 0;
};

const hasOwnText = (el) => {
  for (let n = el.firstChild; n; n = n.nextSibling) {
    if (n.nodeType === 3 && n.data.trim().length > 0) return true;
  }
  return false;
};
const textMemo = new Map();
const hasText = (el) => {
  if (textMemo.has(el)) return textMemo.get(el);
  let found = false;
  for (let n = el.firstChild; n && !found; n = n.nextSibling) {
    if (n.nodeType === 3) found = n.data.trim().length > 0;
    else if (n.nodeType === 1 && !SKIP.has(n.localName)) found = hasText(n);
  }
  textMemo.set(el, found);
  return found;
};

// The containing block chain: the elements whose overflow can clip `el`.
const makesBlock = (s) => s.transform !== 'none' || s.perspective !== 'none' || s.filter !== 'none'
  || /paint|layout|strict|content/.test(s.contain || '');
const blockOf = (el) => {
  const pos = cs(el).position;
  if (pos !== 'absolute' && pos !== 'fixed') return el.parentElement;
  for (let p = el.parentElement; p; p = p.parentElement) {
    const s = cs(p);
    if (makesBlock(s) || (pos === 'absolute' && s.position !== 'static')) return p;
  }
  return null;
};
const clipsContent = (s) => s.overflowX !== 'visible' || s.overflowY !== 'visible';
const clipperMemo = new Map();
const clippersOf = (el) => {
  if (clipperMemo.has(el)) return clipperMemo.get(el);
  const out = [];
  let p = blockOf(el);
  for (let depth = 0; p && p !== html && p !== doc.body && depth < 200; depth++) {
    if (clipsContent(cs(p))) out.push(p);
    p = blockOf(p);
  }
  clipperMemo.set(el, out);
  return out;
};
// The part of the element's box that an ancestor's overflow leaves showing; null when none.
const shownRect = (el) => {
  const r = rectOf(el);
  let left = r.left;
  let top = r.top;
  let right = r.right;
  let bottom = r.bottom;
  for (const c of clippersOf(el)) {
    const cr = rectOf(c);
    left = Math.max(left, cr.left + c.clientLeft);
    top = Math.max(top, cr.top + c.clientTop);
    right = Math.min(right, cr.left + c.clientLeft + c.clientWidth);
    bottom = Math.min(bottom, cr.top + c.clientTop + c.clientHeight);
  }
  if (right <= left || bottom <= top) return null;
  return { left, top, right, bottom, width: right - left, height: bottom - top };
};
const fixedMemo = new Map();
const inFixed = (el) => {
  if (!el || el === html) return false;
  if (fixedMemo.has(el)) return fixedMemo.get(el);
  const fixed = cs(el).position === 'fixed' || inFixed(el.parentElement);
  fixedMemo.set(el, fixed);
  return fixed;
};

// A CSS selector that finds the element: its id when unique, else a path of tag, first class and
// :nth-of-type from the nearest ancestor with a unique id.
const esc = (s) => CSS.escape(s);
const selectorOf = (el) => {
  const parts = [];
  for (let node = el; node && node.nodeType === 1; node = node.parentElement) {
    if (node.id && doc.querySelectorAll('#' + esc(node.id)).length === 1) {
      parts.unshift('#' + esc(node.id));
      break;
    }
    if (node === html) {
      parts.unshift('html');
      break;
    }
    let part = esc(node.localName);
    const cls = typeof node.className === 'string' ? node.className.trim().split(/\s+/)[0] : '';
    if (cls && cls.length <= 30) part += '.' + esc(cls);
    const parent = node.parentElement;
    if (parent) {
      const same = Array.from(parent.children).filter((c) => c.localName === node.localName);
      if (same.length > 1) part += ':nth-of-type(' + (same.indexOf(node) + 1) + ')';
    }
    parts.unshift(part);
  }
  return parts.join(' > ');
};
const snippet = (el, max = 40) => {
  const text = (el.textContent || '').replace(/\s+/g, ' ').trim();
  return text.length > max ? text.slice(0, max) + '…' : text;
};
const px = (n) => Math.round(n) + 'px';

// The report: each kind keeps its count and its first examples, and each element is counted
// once per kind.
const found = new Map();
const counted = new Map();
const report = (kind, el, summary, box) => {
  let seen = counted.get(kind);
  if (!seen) {
    seen = new WeakSet();
    counted.set(kind, seen);
  }
  if (seen.has(el)) return;
  seen.add(el);
  let entry = found.get(kind);
  if (!entry) {
    entry = { kind, count: 0, examples: [] };
    found.set(kind, entry);
  }
  entry.count += 1;
  if (entry.examples.length >= maxExamples) return;
  const r = box || rectOf(el);
  entry.examples.push({
    target: selectorOf(el),
    summary: summary.slice(0, summaryChars),
    x: Math.round(r.left + scrollX),
    y: Math.round(r.top + scrollY),
    width: Math.round(r.width),
    height: Math.round(r.height),
  });
};

// The visible elements the checks work on.
const nodes = [];
const counts = { elements: 0, text: 0, interactive: 0, images: 0 };
for (const el of all) {
  if (SKIP.has(el.localName) || isSvgPart(el) || !visible(el)) continue;
  const node = { el, s: cs(el), r: rectOf(el), own: hasOwnText(el), interactive: isInteractive(el) };
  nodes.push(node);
  counts.elements += 1;
  if (node.own) counts.text += 1;
  if (node.interactive) counts.interactive += 1;
  if (el.localName === 'img' || el.localName === 'svg') counts.images += 1;
}

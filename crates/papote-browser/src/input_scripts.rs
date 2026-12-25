//! What the core runs inside a page for the input requests (piece 3): find the element named,
//! describe it, bring it into view, tell what covers a point, focus it, place the caret. The
//! input itself is never a script: it goes through CDP's `Input` domain, so the page sees
//! trusted events. Every value put into a script goes through JSON, never as code.

use serde_json::Value;

/// Shared by the functions below, put in front of each.
///
/// - `norm`: whitespace collapsed and trimmed, how texts are matched;
/// - `shown`: whether an element has a box and is not hidden;
/// - `isField`: an element `type` types into;
/// - `ownText`: what an element shows, as `text` matches it. A field's own value is never
///   used, so a description never repeats what was typed;
/// - `labelsOf`: a field's names, as `label` matches them;
/// - `describe`: an element in a few words, for the answers and the errors.
const HELPERS: &str = r#"
const norm = (s) => (s || '').replace(/\s+/g, ' ').trim();
const shown = (el) => {
  if (!el || !el.getClientRects().length) return false;
  const style = getComputedStyle(el);
  return style.visibility !== 'hidden' && style.display !== 'none';
};
const NOT_TYPED = ['button', 'submit', 'reset', 'checkbox', 'radio', 'file', 'image', 'hidden', 'range', 'color'];
const isField = (el) => !!el && (el.isContentEditable || el.tagName === 'TEXTAREA'
  || (el.tagName === 'INPUT' && !NOT_TYPED.includes(el.type)));
const isButtonInput = (el) => el.tagName === 'INPUT' && ['button', 'submit', 'reset'].includes(el.type);
const labelsOf = (el) => {
  const names = [el.getAttribute('aria-label'), el.getAttribute('placeholder'), el.getAttribute('title')];
  if (el.labels) for (const label of el.labels) names.push(label.innerText);
  for (const id of (el.getAttribute('aria-labelledby') || '').split(/\s+/).filter(Boolean)) {
    const named = document.getElementById(id);
    if (named) names.push(named.innerText);
  }
  return names.map(norm).filter(Boolean);
};
const ownText = (el) => {
  if (isButtonInput(el)) return el.value;
  if (isField(el) || el.tagName === 'SELECT') return labelsOf(el)[0] || '';
  return el.innerText || el.getAttribute('aria-label') || '';
};
const describe = (el) => {
  if (!el) return 'nothing';
  if (el === document.body || el === document.documentElement) return 'the page (' + el.tagName.toLowerCase() + ')';
  const cut = (s) => (s.length > 40 ? s.slice(0, 40) + '…' : s);
  let d = cut(el.tagName.toLowerCase());
  if (el.id) d += '#' + cut(el.id);
  else if (el.classList && el.classList.length) d += '.' + cut(el.classList[0]);
  const text = norm(ownText(el));
  if (text) d += ' "' + cut(text) + '"';
  return d;
};
"#;

/// The fields `label` looks among.
const FIELDS: &str = r#"input,textarea,[contenteditable=""],[contenteditable="true"]"#;

/// `function` with [`HELPERS`] put at the start of its body.
fn with_helpers(function: &str) -> String {
    function.replacen("{", &format!("{{{HELPERS}"), 1)
}

/// A JS literal of `text`.
fn literal(text: &str) -> String {
    Value::String(text.to_owned()).to_string()
}

/// The one element `selector` matches, as an object; else how many matched, or the string
/// `"invalid"` for a selector the page cannot parse.
pub(crate) fn by_selector(selector: &str) -> String {
    format!(
        "(() => {{ let found; try {{ found = document.querySelectorAll({}); }} \
         catch (e) {{ return 'invalid'; }} return found.length === 1 ? found[0] : found.length; }})()",
        literal(selector)
    )
}

/// The one visible element that shows `text` (whole, whitespace collapsed: its text, a
/// button's value or its `aria-label`), the innermost when several nest; else how many did.
/// With `field`, the one field whose label, placeholder or `aria-label` is `text`.
pub(crate) fn by_text(text: &str, field: bool) -> String {
    let body = format!(
        r#"() {{
const want = norm({want});
if ({field}) {{
  const hits = Array.from(document.querySelectorAll({fields})).filter((el) => shown(el) && labelsOf(el).includes(want));
  return hits.length === 1 ? hits[0] : hits.length;
}}
const piece = want.split(' ').reduce((a, b) => (b.length > a.length ? b : a), '');
const hits = [];
for (const el of document.querySelectorAll('body, body *')) {{
  const aria = norm(el.getAttribute('aria-label'));
  if (aria !== want && !isButtonInput(el) && !(el.textContent || '').includes(piece)) continue;
  const text = norm(isButtonInput(el) ? el.value : el.innerText);
  if ((text === want || aria === want) && shown(el)) hits.push(el);
}}
const inner = hits.filter((el) => !hits.some((other) => other !== el && el.contains(other)));
return inner.length === 1 ? inner[0] : inner.length;
}}"#,
        want = literal(text),
        field = field,
        fields = literal(FIELDS),
    );
    format!("(function {})()", with_helpers(&body))
}

/// On an element: `{ description, field }`, `field` true when `type` can type into it (not
/// disabled nor read-only).
pub(crate) fn describe() -> String {
    with_helpers(
        "function () { return { description: describe(this), \
         field: isField(this) && !this.disabled && !this.readOnly }; }",
    )
}

/// On an element: scrolls it to the middle of the window and answers its box there and
/// whether it is shown.
pub(crate) fn shape() -> String {
    with_helpers(
        "function () { this.scrollIntoView({ block: 'center', inline: 'center' }); \
         const b = this.getBoundingClientRect(); \
         return { x: b.x, y: b.y, width: b.width, height: b.height, \
         visible: b.width > 0 && b.height > 0 && shown(this) }; }",
    )
}

/// On an element: scrolls it to the middle of the window (so what loads on view is drawn) and
/// answers its box from the document's top-left corner, as a screenshot's clip is given.
pub(crate) fn document_box() -> String {
    with_helpers(
        "function () { this.scrollIntoView({ block: 'center', inline: 'center' }); \
         const b = this.getBoundingClientRect(); \
         return { x: b.left + window.scrollX, y: b.top + window.scrollY, \
         width: b.width, height: b.height }; }",
    )
}

/// On an element, given a point: `null` when the element or one inside it is there, else what
/// covers it, described.
pub(crate) fn covering() -> String {
    with_helpers(
        "function (x, y) { const there = document.elementFromPoint(x, y); \
         if (there && (there === this || this.contains(there))) return null; \
         return describe(there); }",
    )
}

/// On an element: focuses it and answers whether it holds the focus. The page's body or root
/// takes the focus off any field instead, so keys go to the page.
pub(crate) const FOCUS: &str = "function () { \
    if (this === document.body || this === document.documentElement) { \
      const active = document.activeElement; \
      if (active && active !== document.body && typeof active.blur === 'function') active.blur(); \
      return true; } \
    this.focus(); const a = document.activeElement; return a === this || this.contains(a); }";

/// On an element: whether it is, or holds, the element that has the focus (a field the person
/// may be typing in). The page's body holds every focused field, as it takes the focus off one.
pub(crate) const HOLDS_FOCUS: &str = "function () { \
    const a = document.activeElement; \
    if (!a || a === document.body || a === document.documentElement) return false; \
    return a === this || this.contains(a); }";

/// On a field: selects all it holds, so the next key replaces it; answers whether it held
/// anything.
pub(crate) const SELECT_ALL: &str = "function () { \
    if (typeof this.select === 'function') { this.select(); return this.value.length > 0; } \
    const range = document.createRange(); range.selectNodeContents(this); \
    const s = window.getSelection(); s.removeAllRanges(); s.addRange(range); \
    return (this.textContent || '').length > 0; }";

/// On a field: puts the caret after what it holds, so typing appends.
pub(crate) const CARET_TO_END: &str = "function () { \
    if (typeof this.setSelectionRange === 'function' && typeof this.value === 'string') { \
      try { const n = this.value.length; this.setSelectionRange(n, n); } catch (e) {} return; } \
    const range = document.createRange(); range.selectNodeContents(this); range.collapse(false); \
    const s = window.getSelection(); s.removeAllRanges(); s.addRange(range); }";

/// Where key events go now: the focused element, described, or the page.
pub(crate) fn focused() -> String {
    format!(
        "(function {})()",
        with_helpers(
            "() { const el = document.activeElement; \
             if (!el || el === document.body || el === document.documentElement) \
             return 'the page (body)'; return describe(el); }",
        )
    )
}

/// On an element: the centre of its part inside the window, or `null` when none of it is.
/// Nothing is scrolled.
pub(crate) const VISIBLE_CENTRE: &str = "function () { \
    const b = this.getBoundingClientRect(); \
    const left = Math.max(b.left, 0), top = Math.max(b.top, 0); \
    const right = Math.min(b.right, window.innerWidth), bottom = Math.min(b.bottom, window.innerHeight); \
    if (right <= left || bottom <= top) return null; \
    return { x: (left + right) / 2, y: (top + bottom) / 2 }; }";

/// The element at a point of the window, described.
pub(crate) fn element_at(x: f64, y: f64) -> String {
    format!(
        "(function {})()",
        with_helpers(&format!(
            "() {{ return describe(document.elementFromPoint({x}, {y})); }}"
        ))
    )
}

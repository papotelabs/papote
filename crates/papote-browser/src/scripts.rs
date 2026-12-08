//! What the core runs inside a page to read it, and how the accessibility tree is written as
//! text. Every value put into a script goes through JSON, so a selector or a stored value
//! never becomes code.

use serde_json::Value;
use std::collections::{BTreeMap, HashMap};

/// The longest text `read` answers, in characters.
pub(crate) const MAX_TEXT: usize = 100_000;
/// The most scroll containers `read` answers.
pub(crate) const MAX_CONTAINERS: usize = 200;

/// A JS string literal holding `text`.
fn literal(text: &str) -> String {
    Value::String(text.to_owned()).to_string()
}

/// Run before the scripts of every new document until removed (at the `open`'s `load`): writes
/// `items` into the `localStorage` of the top-level document of `origin` (the origin of the URL
/// the `open` names), so never into a redirect target of another site or any frame. A document
/// whose storage is refused is left alone.
pub(crate) fn write_local_storage(items: &BTreeMap<String, String>, origin: &str) -> String {
    let items = serde_json::to_string(items).unwrap_or_else(|_| "{}".into());
    format!(
        "(() => {{ if (window !== window.top || location.origin !== {origin}) return; \
         try {{ const items = {items}; \
         for (const k of Object.keys(items)) localStorage.setItem(k, items[k]); }} \
         catch (e) {{}} }})()",
        origin = literal(origin)
    )
}

/// The origin `url` writes `localStorage` values into, as `location.origin` reads it; `None`
/// for a URL with no storage of its own (an opaque origin: `about:`, `data:`, a bad URL).
pub(crate) fn storage_origin(url: &str) -> Option<String> {
    let origin = url::Url::parse(url).ok()?.origin();
    origin.is_tuple().then(|| origin.ascii_serialization())
}

/// The page's address and title.
pub(crate) const WHERE: &str = "({ url: location.href, title: document.title })";

/// The visible text of the element `selector` finds, or of the page; `null` when nothing
/// matches. Cut in the page one past [`MAX_TEXT`], so a huge page does not cross the channel
/// whole and [`cut_text`] still tells it was cut.
pub(crate) fn text_of(selector: Option<&str>) -> String {
    let target = match selector {
        Some(s) => format!("document.querySelector({})", literal(s)),
        None => "(document.body || document.documentElement)".into(),
    };
    // In UTF-16 units: a character is at most two, so this keeps at least MAX_TEXT + 1.
    let most = (MAX_TEXT + 1) * 2;
    format!(
        "(() => {{ const el = {target}; if (!el) return null; \
         return (el.innerText ?? el.textContent ?? '').slice(0, {most}); }})()"
    )
}

/// Whether the page's text holds `text`.
pub(crate) fn has_text(text: &str) -> String {
    format!(
        "(() => {{ const el = document.body || document.documentElement; \
         return !!el && (el.innerText ?? el.textContent ?? '').includes({}); }})()",
        literal(text)
    )
}

/// Whether an element matches `selector`; a bad selector throws, which the caller reports.
pub(crate) fn has_element(selector: &str) -> String {
    format!("!!document.querySelector({})", literal(selector))
}

/// The scroll containers: the document's scrolling element, then every element whose
/// `overflow-x` or `overflow-y` is `auto`, `scroll` or `overlay`, with a selector that finds
/// each.
pub(crate) fn scroll_containers() -> String {
    format!(
        r#"(() => {{
  const root = document.scrollingElement || document.documentElement;
  const path = (el) => {{
    if (el === document.documentElement) return 'html';
    if (el === document.body) return 'body';
    const parts = [];
    for (let e = el; e && e.nodeType === 1 && e !== document.documentElement; e = e.parentElement) {{
      if (e.id) {{ parts.unshift('#' + CSS.escape(e.id)); break; }}
      let part = e.tagName.toLowerCase();
      const parent = e.parentElement;
      if (parent) {{
        const same = Array.from(parent.children).filter((c) => c.tagName === e.tagName);
        if (same.length > 1) part += ':nth-of-type(' + (same.indexOf(e) + 1) + ')';
      }}
      parts.unshift(part);
    }}
    return parts.join(' > ');
  }};
  const scrolls = (v) => v === 'auto' || v === 'scroll' || v === 'overlay';
  const out = [];
  const rest = Array.from(document.querySelectorAll('body, body *')).filter((e) => e !== root);
  for (const el of [root, ...rest]) {{
    if (out.length >= {MAX_CONTAINERS}) break;
    const s = getComputedStyle(el);
    if (el !== root && !(scrolls(s.overflowX) || scrolls(s.overflowY))) continue;
    out.push({{ el, selector: path(el), scrollTop: el.scrollTop, scrollLeft: el.scrollLeft,
      scrollHeight: el.scrollHeight, scrollWidth: el.scrollWidth,
      clientHeight: el.clientHeight, clientWidth: el.clientWidth,
      overflowX: s.overflowX, overflowY: s.overflowY,
      overscrollBehavior: s.overscrollBehavior }});
  }}
  return out.map(({{ el, ...fields }}) => fields);
}})()"#
    )
}

/// Roles left out of the tree when they have no name: they only wrap others.
const WRAPPERS: [&str; 3] = ["generic", "none", "presentation"];
/// Properties written after a node's name when set.
const STATES: [&str; 9] = [
    "focused", "disabled", "checked", "pressed", "expanded", "selected", "required", "invalid",
    "level",
];

/// The accessibility tree of `Accessibility.getFullAXTree`'s `nodes`, one node a line,
/// indented two spaces a level: `role "name"`, its value, its states. Ignored nodes, inline
/// text boxes and unnamed wrappers are left out, their children lifted. Answers the text and
/// whether it was cut at [`MAX_TEXT`].
pub(crate) fn ax_outline(nodes: &[Value]) -> (String, bool) {
    let id = |n: &Value| n.get("nodeId").and_then(Value::as_str).map(str::to_owned);
    let by_id: HashMap<String, &Value> = nodes.iter().filter_map(|n| Some((id(n)?, n))).collect();
    let roots = nodes.iter().filter(|n| {
        n.get("parentId")
            .is_none_or(|p| !by_id.contains_key(p.as_str().unwrap_or("")))
    });
    let mut out = String::new();
    let mut stack: Vec<(&Value, usize)> = roots.rev().map(|n| (n, 0)).collect();
    while let Some((node, depth)) = stack.pop() {
        let line = ax_line(node);
        let child_depth = if line.is_some() { depth + 1 } else { depth };
        if let Some(line) = line {
            if out.len() + line.len() + depth * 2 + 1 > MAX_TEXT {
                return (out, true);
            }
            out.push_str(&"  ".repeat(depth));
            out.push_str(&line);
            out.push('\n');
        }
        let children = node.get("childIds").and_then(Value::as_array);
        for child in children.into_iter().flatten().rev() {
            if let Some(child) = child.as_str().and_then(|c| by_id.get(c)) {
                stack.push((child, child_depth));
            }
        }
    }
    (out, false)
}

/// One node's line, or `None` when it is left out.
fn ax_line(node: &Value) -> Option<String> {
    if node.get("ignored").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    let value_of = |key: &str| node.pointer(&format!("/{key}/value")).cloned();
    let role = value_of("role")?.as_str().unwrap_or_default().to_owned();
    let name = value_of("name")
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default();
    if role == "InlineTextBox" || (name.is_empty() && WRAPPERS.contains(&role.as_str())) {
        return None;
    }
    let mut line = role;
    if !name.is_empty() {
        line.push_str(&format!(" {}", literal(&name)));
    }
    if let Some(value) = value_of("value").filter(|v| !v.is_null() && v != "") {
        let shown = value
            .as_str()
            .map(literal)
            .unwrap_or_else(|| value.to_string());
        line.push_str(&format!(" value={shown}"));
    }
    let states: Vec<String> = node
        .get("properties")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|p| {
            let name = p.get("name")?.as_str()?;
            if !STATES.contains(&name) {
                return None;
            }
            match p.pointer("/value/value")? {
                Value::Bool(true) => Some(name.to_owned()),
                Value::Bool(false) => None,
                Value::String(s) if s == "false" => None,
                Value::String(s) if s == "true" => Some(name.to_owned()),
                other => Some(format!(
                    "{name}={}",
                    other
                        .as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| other.to_string())
                )),
            }
        })
        .collect();
    if !states.is_empty() {
        line.push_str(&format!(" [{}]", states.join(", ")));
    }
    Some(line)
}

/// `text` cut at [`MAX_TEXT`] characters, and whether it was.
pub(crate) fn cut_text(text: String) -> (String, bool) {
    match text.char_indices().nth(MAX_TEXT) {
        Some((end, _)) => (text[..end].to_owned(), true),
        None => (text, false),
    }
}

#[cfg(test)]
#[path = "scripts_tests.rs"]
mod tests;

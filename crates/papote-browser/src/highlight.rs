//! `browser.screenshot`'s `highlight`: outlines drawn over the page just before the image is
//! taken, and removed right after.
//!
//! **The overlay is the core's, not the page's.** One container is added to the document, by
//! a script of the core's isolated world ([`crate::world`]): the page's scripts cannot call it
//! nor reach what it keeps in its world, its shadow root is closed (the page cannot read the
//! outlines, nor reach them through `host.shadowRoot`), and no page element's style or
//! attribute is touched. The container sits in the browser's top layer (a manual popover, over
//! any open dialog) with the highest z-index as the fallback, and takes no pointer event. The
//! page can still see that the container is in its document (a `MutationObserver` or
//! `document.documentElement.lastElementChild`): that cannot be hidden from the page's own
//! document. Outlines are placed in document coordinates, so they line up whether the shot is
//! the window, the whole page or one element.

use crate::page::Page;
use papote_core::plugin::browser::{BrowserFailure, Highlight, Highlighted};
use serde_json::{Value, json};

/// The red of the outlines and badges.
const RED: &str = "#e11d48";

/// Draws the entries given as `entries` (`[{ selector, label }]`) and answers how many
/// elements each matched. `bounded`: the shot is the window, so a badge stays inside the
/// window rather than the document.
fn draw_script(entries: &Value, bounded: bool) -> String {
    format!(
        r#"(async function (entries, bounded) {{
  const old = globalThis.__papoteHighlight;
  if (old) old.remove();
  const host = document.createElement('div');
  host.style.cssText = 'all:initial;position:absolute;left:0;top:0;width:0;height:0;\
overflow:visible;pointer-events:none;z-index:2147483647;display:block';
  try {{ host.popover = 'manual'; }} catch (e) {{}}
  const root = host.attachShadow({{ mode: 'closed' }});
  const sx = window.scrollX, sy = window.scrollY;
  const de = document.documentElement;
  const minX = bounded ? sx : 0, minY = bounded ? sy : 0;
  const maxX = bounded ? sx + de.clientWidth : Math.max(de.scrollWidth, de.clientWidth);
  const counts = [];
  const badges = [];
  for (const entry of entries) {{
    let found = [];
    try {{ found = Array.from(document.querySelectorAll(entry.selector)); }} catch (e) {{}}
    counts.push(found.length);
    for (const el of found) {{
      const r = el.getBoundingClientRect();
      if (r.width <= 0 || r.height <= 0) continue;
      const box = document.createElement('div');
      box.style.cssText = 'position:absolute;box-sizing:border-box;pointer-events:none;' +
        'outline:3px solid {red};outline-offset:2px;left:' + (r.left + sx) + 'px;top:' +
        (r.top + sy) + 'px;width:' + r.width + 'px;height:' + r.height + 'px';
      root.appendChild(box);
      if (entry.label) {{
        const badge = document.createElement('div');
        badge.textContent = entry.label;
        badge.style.cssText = 'position:absolute;pointer-events:none;white-space:nowrap;' +
          'font:12px/16px sans-serif;color:#fff;background:{red};padding:0 4px;' +
          'visibility:hidden';
        root.appendChild(badge);
        badges.push([badge, r.left + sx - 5, r.top + sy - 5]);
      }}
    }}
  }}
  document.documentElement.appendChild(host);
  try {{ if (host.popover) host.showPopover(); }} catch (e) {{}}
  for (const [badge, x, y] of badges) {{
    const w = badge.offsetWidth, h = badge.offsetHeight;
    const left = Math.max(minX, Math.min(x, maxX - w));
    const top = Math.max(minY, y - h);
    badge.style.left = left + 'px';
    badge.style.top = top + 'px';
    badge.style.visibility = 'visible';
  }}
  globalThis.__papoteHighlight = host;
  await new Promise((done) => {{
    const timer = setTimeout(done, 300);
    requestAnimationFrame(() => requestAnimationFrame(() => {{ clearTimeout(timer); done(); }}));
  }});
  return counts;
}})({entries}, {bounded})"#,
        red = RED,
        entries = entries,
        bounded = bounded,
    )
}

/// Removes the container, when there is one.
const CLEAR_SCRIPT: &str = "(function () { const host = globalThis.__papoteHighlight; \
    if (host) { host.remove(); delete globalThis.__papoteHighlight; } return true; })()";

impl Page {
    /// Draws `entries` over the page and answers each one's selector with how many elements it
    /// matched. The caller removes the overlay with [`Page::clear_highlight`], whatever
    /// follows.
    pub(crate) async fn highlight(
        &self,
        entries: &[Highlight],
        bounded: bool,
    ) -> Result<Vec<Highlighted>, BrowserFailure> {
        let wire: Vec<Value> = entries
            .iter()
            .map(|e| json!({ "selector": e.selector, "label": e.label }))
            .collect();
        let counts = self
            .evaluate(&draw_script(&Value::Array(wire), bounded))
            .await?;
        let counts = counts.as_array().cloned().unwrap_or_default();
        Ok(entries
            .iter()
            .zip(counts.iter().chain(std::iter::repeat(&Value::Null)))
            .map(|(entry, count)| Highlighted {
                selector: entry.selector.clone(),
                matched: count
                    .as_u64()
                    .map_or(0, |n| u32::try_from(n).unwrap_or(u32::MAX)),
            })
            .collect())
    }

    /// Removes the overlay [`Page::highlight`] added. A page already gone has none: the
    /// failure is left.
    pub(crate) async fn clear_highlight(&self) {
        let _ = self.evaluate(CLEAR_SCRIPT).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_script_carries_its_entries_as_data() {
        let entries = json!([{ "selector": "a');alert(1);('", "label": null }]);
        let script = draw_script(&entries, true);
        assert!(script.contains(r#""selector":"a');alert(1);('""#));
        assert!(script.ends_with(", true)"));
        assert!(script.contains("3px solid #e11d48"));
        assert!(script.contains("outline-offset:2px"));
        assert!(script.contains("mode: 'closed'"));
    }
}

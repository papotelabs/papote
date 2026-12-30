
// ---- Part 3: overlapping boxes, covered controls, controls outside the window. ----

// Overlap: siblings with text or controls whose boxes intersect by more than 3px each way. Left
// out: overlays (positioned out of the flow, layered by z-index, transformed, click-through),
// floats (the next block's box runs under a float on purpose), negative margins and inline text
// that wraps over several lines.
const negativeMargin = (s) => Number.parseFloat(s.marginTop) < 0 || Number.parseFloat(s.marginRight) < 0
  || Number.parseFloat(s.marginBottom) < 0 || Number.parseFloat(s.marginLeft) < 0;
const isSolid = (n) => {
  const { el, s } = n;
  if (s.position === 'absolute' || s.position === 'fixed' || s.position === 'sticky') return false;
  if (s.zIndex !== 'auto' || s.transform !== 'none' || s.pointerEvents === 'none') return false;
  if (s.float !== 'none' || negativeMargin(s)) return false;
  if (s.display === 'inline' && !REPLACED.has(el.localName) && el.getClientRects().length !== 1) return false;
  return n.interactive || hasText(el);
};
const siblings = new Map();
for (const n of nodes) {
  if (!isSolid(n) || !n.el.parentElement) continue;
  const list = siblings.get(n.el.parentElement);
  if (list) list.push(n);
  else siblings.set(n.el.parentElement, [n]);
}
for (const list of siblings.values()) {
  if (list.length < 2) continue;
  if (list.length > 400) capped = true;
  const group = list.slice(0, 400).sort((a, b) => a.r.top - b.r.top);
  for (let i = 0; i < group.length; i++) {
    for (let j = i + 1; j < group.length; j++) {
      const a = group[i];
      const b = group[j];
      if (b.r.top >= a.r.bottom - 3) break;
      const w = Math.min(a.r.right, b.r.right) - Math.max(a.r.left, b.r.left);
      const h = Math.min(a.r.bottom, b.r.bottom) - Math.max(a.r.top, b.r.top);
      if (w > 3 && h > 3) {
        report('overlap', a.el, 'overlaps ' + selectorOf(b.el) + ' by ' + px(w) + ' × ' + px(h));
        break;
      }
    }
  }
}

// Covered: another element sits over the centre of what is showing of a control. Modals,
// popovers, menus and bars over content that scrolls under them are left out.
const overlayOf = (el) => {
  for (let e = el; e && e !== html; e = e.parentElement) {
    const s = cs(e);
    if (s.position === 'fixed' || s.position === 'sticky') return { el: e, fixed: true };
    if (s.position === 'absolute' && s.zIndex !== 'auto') return { el: e, fixed: false };
  }
  return null;
};
for (const n of nodes) {
  if (!n.interactive) continue;
  const shown = shownRect(n.el);
  if (shown === null) continue;
  const x = (shown.left + shown.right) / 2;
  const y = (shown.top + shown.bottom) / 2;
  if (x < 0 || y < 0 || x >= vw || y >= vh) continue;
  const top = doc.elementFromPoint(x, y);
  if (!top || top === n.el || n.el.contains(top) || top.contains(n.el)) continue;
  const label = top.closest('label');
  if (label && label.control === n.el) continue;
  if (top.closest('dialog, [aria-modal="true"], [role="dialog"], [role="alertdialog"], [popover]')) continue;
  const overlay = overlayOf(top);
  if (overlay) {
    const o = rectOf(overlay.el);
    const backdrop = o.width >= vw * 0.8 && o.height >= vh * 0.8;
    if (!overlay.fixed || backdrop || scrollY > 0) continue;
  }
  report('covered', n.el, 'its centre (' + Math.round(x) + ', ' + Math.round(y) + ') is covered by '
    + selectorOf(top), shown);
}

// Off the window: a control partly past the left edge (the page never scrolls there) or past the
// right edge where the page cannot scroll sideways (or where it is fixed in place).
{
  const rootX = cs(html).overflowX;
  const effective = rootX === 'visible' ? cs(doc.body).overflowX : rootX;
  const canScrollX = html.scrollWidth > html.clientWidth + 1 && effective !== 'hidden' && effective !== 'clip';
  for (const n of nodes) {
    if (!n.interactive) continue;
    const shown = shownRect(n.el);
    if (shown === null) continue;
    // The page scrolls sideways by scrollX when it is not fixed: a box at document x >= 0 is
    // reachable. Only what sits left of the document's origin (or of the window, when fixed) is not.
    const reach = inFixed(n.el) ? 0 : scrollX;
    const left = shown.left + reach < -1 && shown.right + reach > 1;
    const right = shown.right > vw + 1 && shown.left < vw - 1 && (inFixed(n.el) || !canScrollX);
    if (left) {
      report('off-viewport', n.el, 'starts ' + px(-(shown.left + reach)) + ' left of the window and the page cannot scroll there', shown);
    } else if (right) {
      report('off-viewport', n.el, 'ends ' + px(shown.right - vw) + ' past the right edge of the '
        + vw + 'px window and the page cannot scroll there', shown);
    }
  }
}

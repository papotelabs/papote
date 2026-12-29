
// ---- Part 5: almost aligned. ----
// Siblings in one flex or grid row whose tops (or, for text, first lines) differ by 1 to 3px, and
// items of one column whose left edges differ by 1 to 3px from their neighbours'. Containers that
// centre, end-align or baseline-align their items are left out: their items differ on purpose.

const NEAR = (d) => d >= 1 && d <= 3;
const inFlow = (n) => n.s.position !== 'absolute' && n.s.position !== 'fixed' && n.s.float === 'none'
  && n.s.display !== 'inline' && !n.s.display.startsWith('table');
const children = new Map();
for (const n of nodes) {
  if (!inFlow(n) || !n.el.parentElement) continue;
  const list = children.get(n.el.parentElement);
  if (list) list.push(n);
  else children.set(n.el.parentElement, [n]);
}

const firstLine = (el) => {
  const walker = doc.createTreeWalker(el, NodeFilter.SHOW_TEXT);
  for (let t = walker.nextNode(), i = 0; t && i < 20; t = walker.nextNode(), i++) {
    if (t.data.trim().length === 0 || !t.parentElement || cssHidden(t.parentElement)) continue;
    range.selectNodeContents(t);
    const q = range.getClientRects()[0];
    if (!q || q.height === 0) continue;
    const s = cs(t.parentElement);
    return { top: q.top, font: s.fontSize + '|' + s.lineHeight + '|' + s.fontFamily };
  }
  return null;
};
const placeable = (s) => s === 'auto' || s === 'normal' || s === 'stretch' || s === 'flex-start'
  || s === 'start' || s === 'self-start';

for (const [parent, list] of children) {
  const ps = cs(parent);
  const flex = ps.display.includes('flex');
  const grid = ps.display.includes('grid');
  if ((!flex && !grid) || (flex && ps.flexDirection.startsWith('column')) || list.length < 2) continue;
  if (ps.alignItems === 'baseline' || ps.alignItems === 'first baseline' || ps.alignItems === 'last baseline') continue;
  const start = placeable(ps.alignItems);
  if (list.length > 300) capped = true;
  const byTop = list.slice(0, 300).sort((a, b) => a.r.top - b.r.top);
  // Rows: an item joins the row of the first item it shares half its height with.
  const rows = [];
  for (const n of byTop) {
    const row = rows.find((r) => {
      const h = Math.min(r[0].r.bottom, n.r.bottom) - Math.max(r[0].r.top, n.r.top);
      return h > 0.5 * Math.min(r[0].r.height, n.r.height);
    });
    if (row) row.push(n);
    else rows.push([n]);
  }
  for (const row of rows) {
    row.sort((a, b) => a.r.left - b.r.left);
    for (let i = 1; i < row.length; i++) {
      const a = row[i - 1];
      const b = row[i];
      if (b.r.left < a.r.right - 1) continue;
      const sameHeight = Math.abs(a.r.height - b.r.height) <= 1;
      const free = start && placeable(a.s.alignSelf) && placeable(b.s.alignSelf);
      const pinned = a.s.alignSelf === 'baseline' || b.s.alignSelf === 'baseline';
      if (pinned || !(sameHeight || free)) continue;
      const dy = Math.abs(a.r.top - b.r.top);
      if (NEAR(dy)) {
        report('misaligned', b.el, 'its top is ' + dy.toFixed(1) + 'px off ' + selectorOf(a.el) + ' in the same row');
      } else if (dy < 1) {
        const la = firstLine(a.el);
        const lb = firstLine(b.el);
        if (la && lb && la.font === lb.font && NEAR(Math.abs(la.top - lb.top))) {
          report('misaligned', b.el, 'its first line of text is ' + Math.abs(la.top - lb.top).toFixed(1)
            + 'px off that of ' + selectorOf(a.el) + ' in the same row');
        }
      }
    }
  }
}

// Columns: among three or more siblings whose left edges chain within 3.5px of each other, the
// ones 1 to 3px off the edge most of them share.
const JUSTIFY_START = /^(normal|auto|stretch|start|flex-start|self-start|left|baseline|first baseline)$/;
for (const [parent, list] of children) {
  const ps = cs(parent);
  if (list.length < 3 || /^(center|right|end|-webkit-center)$/.test(ps.textAlign)
    || /^(center|end|flex-end|right)$/.test(ps.alignItems)) continue;
  if (list.length > 300) capped = true;
  // In a grid, justify-items / justify-self place an item inside its cell: only start-like ones
  // line up on the left edge.
  const grid = ps.display.includes('grid');
  const leftPlaced = (n) => {
    if (!grid) return true;
    const js = n.s.justifySelf;
    return JUSTIFY_START.test(js === 'auto' || js === '' ? ps.justifyItems : js);
  };
  const items = list.slice(0, 300).filter((n) => n.r.width >= 8 && n.r.height >= 8 && leftPlaced(n))
    .sort((a, b) => a.r.left - b.r.left);
  let cluster = [];
  const flush = () => {
    if (cluster.length >= 3) {
      const tally = new Map();
      for (const n of cluster) {
        const key = Math.round(n.r.left * 2) / 2;
        tally.set(key, (tally.get(key) || 0) + 1);
      }
      const [edge, same] = Array.from(tally).sort((a, b) => b[1] - a[1])[0];
      if (same >= 2 && same > cluster.length / 2) {
        for (const n of cluster) {
          const d = Math.abs(n.r.left - edge);
          if (NEAR(d)) {
            report('misaligned', n.el, 'its left edge is ' + d.toFixed(1) + 'px off the ' + same
              + ' siblings that share the same left edge');
          }
        }
      }
    }
    cluster = [];
  };
  for (const n of items) {
    if (cluster.length > 0 && n.r.left - cluster[cluster.length - 1].r.left > 3.5) flush();
    cluster.push(n);
  }
  flush();
}

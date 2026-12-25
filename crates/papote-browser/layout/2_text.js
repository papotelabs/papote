
// ---- Part 2: the page wider than the window, text cut off, content spilling out. ----

// Page overflow: the document is wider than the window. The culprits are the topmost visible
// elements that stick out past the right edge and that nothing clips; fixed ones do not scroll.
{
  const slack = html.scrollWidth - html.clientWidth;
  if (slack > 1) {
    const rootX = cs(html).overflowX;
    const effective = rootX === 'visible' ? cs(doc.body).overflowX : rootX;
    const hides = effective === 'hidden' || effective === 'clip';
    const sticksOut = (n) => {
      if (n.r.right <= vw + 1 || inFixed(n.el)) return false;
      const shown = shownRect(n.el);
      return shown !== null && shown.right > vw + 1;
    };
    const culprits = new Set(nodes.filter(sticksOut).map((n) => n.el));
    const top = Array.from(culprits).filter((el) => !culprits.has(el.parentElement));
    top.sort((a, b) => rectOf(b).right - rectOf(a).right);
    const note = hides ? ' (the page hides it with overflow-x: hidden, so it cannot be reached)'
      : ' (the page scrolls sideways)';
    for (const el of top) {
      report('page-overflow', el, 'extends ' + px(rectOf(el).right - vw) + ' past the right edge of the '
        + vw + 'px window' + note);
    }
    if (top.length === 0 && selector === null) {
      report('page-overflow', html, 'the document is ' + html.scrollWidth + 'px wide in a '
        + vw + 'px window, from content no visible element accounts for' + note);
    }
  }
}

// Text cut off: an element that clips its overflow (hidden or clip) and whose own text runs past
// its box, partly or in a line that no longer shows. text-overflow: ellipsis and a line clamp are
// intended cuts: they are listed apart, as `truncated`.
const TEXT_FIELDS = new Set(['input', 'textarea', 'select']);
const range = doc.createRange();
const textCutBy = (el, box, cx, cy) => {
  const walker = doc.createTreeWalker(el, NodeFilter.SHOW_TEXT);
  const overlaps = (q) => q.right > box.left && q.bottom > box.top && q.left < box.right && q.top < box.bottom;
  const beyond = (q) => (cx && q.right > box.right + 1) || (cy && q.bottom > box.bottom + 1);
  let looked = 0;
  // Visible and cut text may sit in different text nodes (two block children): track both
  // across every eligible node of the clipper.
  let cutText = null;
  let cutShows = false;
  let anyInside = false;
  for (let t = walker.nextNode(); t && looked < 400; t = walker.nextNode()) {
    if (t.data.trim().length === 0) continue;
    looked += 1;
    const owner = t.parentElement;
    if (!owner || cssHidden(owner)) continue;
    // Text inside a nested clipper is that element's business.
    const nearest = clippersOf(owner)[0];
    if (nearest && nearest !== el && el.contains(nearest)) continue;
    range.selectNodeContents(t);
    const lines = Array.from(range.getClientRects()).filter((q) => q.width > 0 && q.height > 0);
    const cut = lines.filter(beyond);
    const inside = lines.filter((q) => !beyond(q) && overlaps(q));
    if (inside.length > 0) anyInside = true;
    if (cut.length > 0) {
      if (cutText === null) cutText = t.data.trim().replace(/\s+/g, ' ').slice(0, 40);
      if (cut.some(overlaps)) cutShows = true;
    }
  }
  return cutText !== null && (anyInside || cutShows) ? cutText : null;
};
for (const n of nodes) {
  const { el, s, r } = n;
  const cx = s.overflowX === 'hidden' || s.overflowX === 'clip';
  const cy = s.overflowY === 'hidden' || s.overflowY === 'clip';
  if ((!cx && !cy) || TEXT_FIELDS.has(el.localName) || el === doc.body || el === html) continue;
  const dx = cx ? el.scrollWidth - el.clientWidth : 0;
  const dy = cy ? el.scrollHeight - el.clientHeight : 0;
  if (dx <= 1 && dy <= 1) continue;
  const box = { left: r.left + el.clientLeft, top: r.top + el.clientTop,
    right: r.left + el.clientLeft + el.clientWidth, bottom: r.top + el.clientTop + el.clientHeight };
  const cut = textCutBy(el, box, dx > 1, dy > 1);
  if (cut === null) continue;
  const clamp = s.getPropertyValue('-webkit-line-clamp');
  const ellipsis = dx > 1 && s.textOverflow.includes('ellipsis');
  const clamped = dy > 1 && clamp !== '' && clamp !== 'none';
  const by = (dx > 1 ? px(dx) + ' too wide' : '') + (dx > 1 && dy > 1 ? ', ' : '')
    + (dy > 1 ? px(dy) + ' too tall' : '');
  if (ellipsis || clamped) {
    report('truncated', el, 'text "' + cut + '" is cut with ' + (ellipsis ? 'an ellipsis' : 'a line clamp')
      + ' (content ' + by + ' for the box)');
  } else {
    report('clipped-text', el, 'text "' + cut + '" is cut off: content ' + by + ' for the box, overflow '
      + (cx ? s.overflowX : s.overflowY) + ', no ellipsis');
  }
}

// Content spilling out: a box in the flow that sticks out of a container that neither clips nor
// scrolls, so the spill shows. One report per container.
const CONTAINERS = /^(block|flex|grid|inline-block|inline-flex|inline-grid|flow-root|list-item)$/;
const spilled = new Set();
for (const n of nodes) {
  const { el, s } = n;
  const p = el.parentElement;
  if (!p || p === doc.body || p === html || spilled.has(p)) continue;
  if (s.position === 'absolute' || s.position === 'fixed' || s.transform !== 'none') continue;
  const ps = cs(p);
  if (clipsContent(ps) || !CONTAINERS.test(ps.display) || ps.transform !== 'none') continue;
  const pr = rectOf(p);
  if (pr.width < 2 || pr.height < 2) continue;
  const shown = shownRect(el);
  if (shown === null) continue;
  const right = shown.right - pr.right;
  const below = shown.bottom - pr.bottom;
  if (right <= 2 && below <= 2) continue;
  spilled.add(p);
  const where = right > 2 && below > 2 ? 'the right and bottom edges' : right > 2 ? 'the right edge' : 'the bottom edge';
  report('overflowing', el, 'extends ' + px(Math.max(right, below)) + ' past ' + where + ' of its container '
    + selectorOf(p), shown);
}

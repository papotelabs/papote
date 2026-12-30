
// ---- Part 4: pictures and icons that did not load, controls of size 0. ----
// All of these report as `broken-image`. They look at every element with a box, not only at the
// visible ones, because a broken thing is often the one with no size.

const shorten = (text, max = 60) => (text.length > max ? text.slice(0, max) + '…' : text);
const isSvgImage = (src) => /\.svg([?#]|$)/i.test(src) || src.startsWith('data:image/svg');

// Failed loads, from the page's own resource timing (best effort: only same-origin loads can be
// told, and the browser keeps the last few hundred entries).
let failedUrls = null;
const failedResources = () => {
  if (failedUrls) return failedUrls;
  failedUrls = new Set();
  for (const e of performance.getEntriesByType('resource')) {
    if (!e.name.startsWith(location.origin + '/')) continue;
    if (e.responseStatus >= 400 || (e.responseStatus === 0 && e.decodedBodySize === 0 && e.transferSize === 0)) {
      failedUrls.add(e.name);
    }
  }
  return failedUrls;
};

// Images that finished and have no pixels. A loaded SVG with no intrinsic size also has
// naturalWidth 0 and, synchronously, looks like a failed load (both are `complete`). So an
// SVG-looking URL is skipped unless the resource timing proves the request failed (an HTTP error
// or an empty response); a failed SVG that timing cannot see (cross-origin, data:) is not reported.
for (const el of all) {
  if (el.localName !== 'img' || !rendered(el) || !el.complete || el.naturalWidth > 0) continue;
  const src = el.currentSrc || el.getAttribute('src') || '';
  if (isSvgImage(src) && !failedResources().has(el.currentSrc)) continue;
  report('broken-image', el, src === '' ? 'an <img> with no src' : 'the image failed to load: ' + shorten(src));
}

// SVGs that draw something and have no size, and <use> pointing at a symbol the page lacks.
const DRAWN = 'path, rect, circle, ellipse, line, polyline, polygon, text, image, use, foreignObject';
const DEFS = 'symbol, defs, mask, clipPath, pattern, marker';
for (const el of all) {
  if (el.localName !== 'svg' || !rendered(el)) continue;
  const r = rectOf(el);
  if (r.width === 0 || r.height === 0) {
    const draws = Array.from(el.querySelectorAll(DRAWN)).some((q) => q.closest(DEFS) === null);
    if (draws) {
      report('broken-image', el, 'an <svg> that draws content has a ' + (r.width === 0 ? 'width' : 'height') + ' of 0');
    }
  }
  for (const use of el.querySelectorAll('use')) {
    const ref = use.getAttribute('href') || use.getAttributeNS('http://www.w3.org/1999/xlink', 'href') || '';
    if (ref.length < 2 || ref[0] !== '#') continue;
    let id = ref.slice(1);
    try {
      id = decodeURIComponent(id);
    } catch (e) {
      // Keep the raw id.
    }
    if (!doc.getElementById(id)) {
      report('broken-image', el, '<use> points at #' + shorten(id, 40) + ', which is not in the page');
    }
  }
}

// CSS backgrounds that failed (failedResources is defined at the top of this part).
for (const n of nodes) {
  const bg = n.s.backgroundImage;
  if (bg === 'none' || !bg.includes('url(')) continue;
  for (const m of bg.matchAll(/url\((["']?)(.*?)\1\)/g)) {
    if (failedResources().has(m[2])) {
      report('broken-image', n.el, 'the background image failed to load: ' + shorten(m[2]));
      break;
    }
  }
}

// Icon fonts: an icon class whose glyph is a private-use character and whose font never loaded
// shows as an empty box in a fallback font.
const ICON_CLASS = /icon|glyph|material|(^|\s)(fa|fas|far|fab|fal|fad|mdi|bi|ti|ri)(\s|-|$)/i;
const PUA = /^[\uE000-\uF8FF\u{F0000}-\u{FFFFD}]+$/u;
const unquote = (text) => text.trim().replace(/^["']|["']$/g, '');
const glyphOf = (el) => {
  const own = Array.from(el.childNodes).filter((c) => c.nodeType === 3).map((c) => c.data.trim()).join('');
  if (own && PUA.test(own)) return { glyph: own, s: cs(el) };
  for (const pseudo of ['::before', '::after']) {
    const s = getComputedStyle(el, pseudo);
    const content = s.content;
    if (!content || content.length < 3 || (content[0] !== '"' && content[0] !== "'")) continue;
    const text = content.slice(1, -1).replace(/\\([0-9a-fA-F]{1,6}) ?/g, (_, hex) => String.fromCodePoint(Number.parseInt(hex, 16)));
    if (PUA.test(text)) return { glyph: text, s };
  }
  return null;
};
const SYSTEM_ICONS = /^(segoe (mdl2|fluent)|apple|sf )/i;
const faces = [];
if (doc.fonts) {
  doc.fonts.forEach((f) => faces.push({
    family: unquote(f.family).toLowerCase(), status: f.status, range: f.unicodeRange || '' }));
}
// Whether a face's unicode-range (default: everything) includes the code point.
const covers = (range, cp) => {
  const parts = range.split(',').map((p) => p.trim()).filter((p) => p.length > 0);
  if (parts.length === 0) return true;
  return parts.some((p) => {
    const m = /^u\+([0-9a-f?]+)(?:-([0-9a-f]+))?$/i.exec(p);
    if (!m) return false;
    if (m[1].includes('?')) {
      return cp >= Number.parseInt(m[1].replace(/\?/g, '0'), 16) && cp <= Number.parseInt(m[1].replace(/\?/g, 'f'), 16);
    }
    const lo = Number.parseInt(m[1], 16);
    return cp >= lo && cp <= (m[2] ? Number.parseInt(m[2], 16) : lo);
  });
};
// The page's own text families: a loaded text face in an icon's font list is a fallback, not proof
// that the icon font loaded.
const textFamilies = new Set(getComputedStyle(doc.body || html).fontFamily.split(',')
  .map((f) => unquote(f).toLowerCase()));
const fontState = (s, glyph) => {
  const families = s.fontFamily.split(',').map((f) => unquote(f).toLowerCase());
  if (families.some((f) => SYSTEM_ICONS.test(f))) return 'loaded';
  const cp = glyph.codePointAt(0);
  const mine = faces.filter((f) => families.includes(f.family) && !textFamilies.has(f.family)
    && covers(f.range, cp));
  if (mine.some((f) => f.status === 'loaded')) return 'loaded';
  if (mine.some((f) => f.status === 'loading' || f.status === 'unloaded')) return 'pending';
  return mine.length > 0 ? 'error' : 'missing';
};
for (const n of nodes) {
  const cls = typeof n.el.className === 'string' ? n.el.className : '';
  if (n.el.localName !== 'i' && !ICON_CLASS.test(cls)) continue;
  const icon = glyphOf(n.el);
  if (!icon) continue;
  const state = fontState(icon.s, icon.glyph);
  if (state === 'loaded' || state === 'pending') continue;
  const code = 'U+' + icon.glyph.codePointAt(0).toString(16).toUpperCase();
  report('broken-image', n.el, 'icon glyph ' + code + ' shows in a fallback font: its icon font '
    + (state === 'error' ? 'failed to load' : 'is not declared by any @font-face'));
}

// Links and buttons whose box has a width or a height of 0.
for (const el of all) {
  if (!isInteractive(el) || isSvgPart(el) || el.hidden || !rendered(el) || cs(el).display === 'contents') continue;
  const r = rectOf(el);
  if (r.width > 0 && r.height > 0) continue;
  const what = hasText(el) ? 'with text "' + snippet(el) + '"' : 'with no visible content';
  report('broken-image', el, 'a <' + el.localName + '> ' + what + ' has a ' + (r.width === 0 ? 'width' : 'height') + ' of 0');
}

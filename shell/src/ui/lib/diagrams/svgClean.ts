// An SVG drawn by someone else (Mermaid, a plugin's render frame) made safe to put in the page:
// its text is parsed in an inert document (nothing runs, nothing loads), and what could run or
// reach out is taken out before the element is adopted: no HTML string meets the live page. Its
// `<style>` may stay because the viewer draws it in a shadow root (drawingRoot.ts), where it
// styles the drawing only.

/**
 * Elements no drawing needs, which could run or load something. `foreignObject` stays: Mermaid
 * writes its labels in it, and the HTML inside is held to the same rules. A `use` or `image`
 * keeps only a `#fragment` link (below).
 */
const UNSAFE = "script, iframe, frame, object, embed, link, meta, base, form, input, textarea, button, select, audio, video, img";

/** An attribute that is a link (kept only as a `#fragment`); `xlink:href` and the like are read without their prefix. */
function isLinkAttribute(name: string): boolean {
  const local = name.toLowerCase().replace(/^[^:]*:/, "");
  return local === "href" || local === "src" || local === "action" || local === "formaction";
}

/**
 * A CSS value that names something to load: a `url()` that is not a `#fragment`, an `image()` or
 * `image-set()` (which take a bare string as an address), or a backslash escape before a `(`, which
 * the CSS tokenizer may read as one of those (`u\72l(`).
 */
export const LOADS = /url\((?!#)|image(?:-set)?\(|\\[^;{}(\\]*\(/i;

/** A `<set>` or `<animate>` that changes a link or a handler: its `to` and `values` are checked by nothing. */
function animatesUnsafe(el: Element): boolean {
  const target = (el.getAttribute("attributeName") ?? "").trim();
  return isLinkAttribute(target) || target.toLowerCase().startsWith("on");
}

/**
 * Takes out of `svg` what could run or reach out: unsafe elements, `on…` handlers, links that are
 * not `#fragments`, a value that loads something (`LOADS`), an animation of a link or a handler, and a
 * style sheet that loads something or defines a name for the whole page.
 */
export function clean(svg: Element): void {
  for (const el of svg.querySelectorAll(UNSAFE)) el.remove();
  for (const el of svg.querySelectorAll("set, animate")) if (animatesUnsafe(el)) el.remove();
  for (const el of [svg, ...svg.querySelectorAll("*")]) {
    for (const attr of [...el.attributes]) {
      const name = attr.name.toLowerCase();
      // `background` is a legacy attribute that loads an image from its URL.
      const unsafe = name.startsWith("on") || name === "background" || (isLinkAttribute(name) && !attr.value.trim().startsWith("#")) || LOADS.test(attr.value);
      if (unsafe) el.removeAttribute(attr.name);
    }
  }
  // A style sheet inside the drawing may not load anything either, nor register a custom property
  // or a font face: the specification makes those global even from a shadow root. An at-rule's
  // name written with an escape (`@\69mport`) is one of these in disguise.
  for (const style of svg.querySelectorAll("style")) {
    if (/@\\|@import|@property|@font-face/i.test(style.textContent) || LOADS.test(style.textContent)) style.remove();
  }
}

/** SVG text as an element of this page, parsed where nothing runs and cleaned. */
export function svgOf(markup: string, who = "The drawing"): SVGSVGElement {
  const inert = new DOMParser().parseFromString(markup, "text/html");
  const svg = inert.body.querySelector("svg");
  if (svg === null) throw new Error(`${who} is not an SVG.`);
  clean(svg);
  return document.adoptNode(svg);
}

// An HTML page drawn as an SVG picture (wiki: Mockups plugin › The picture). The shell shows a
// frame's answer only as SVG, after cleaning it: no script, no handler, no link that is not a
// `#fragment`, no form control nor image, and a `style` attribute holding a foreign `url()` dropped
// whole. A `<style>` would apply to the whole app. So the page is laid out here, in the frame's own
// document, and copied out as plain `div`s and `span`s, each with the styles it was drawn with
// written on it, inside one `foreignObject`:
//
// 1. The text is parsed where nothing runs or loads; scripts, frames and links go, and so does
//    every attribute that loads or acts.
// 2. It is laid out at the mockup's width in a shadow root, its style sheets pointed at two
//    wrappers that stand for `<html>` and `<body>` (css.ts), its media queries decided for that width.
// 3. Each element is copied as a `div` or a `span` holding the computed values that differ from
//    what it would get anyway: an inherited property when it differs from its parent's, any other
//    when it differs from a plain `div`'s or `span`'s. Form controls, images and media become
//    look-alikes; `::before` and `::after` with text become spans.
//
// The frame is the same browser as the app, with the same fonts, so the copy wraps as the page did.

import { BODY_CLASS, HTML_CLASS, mockupSheet } from "./css.ts";
import { MAX_ELEMENTS, admit, pictureHeight, pictureWidth } from "./limits.ts";
import { sanitizePage, stripCssUrls } from "./sanitize.ts";
import type { Theme } from "./theme.ts";

const XHTML = "http://www.w3.org/1999/xhtml";
const SVG = "http://www.w3.org/2000/svg";

/** Properties children inherit: written when they differ from the parent's. */
const INHERITED = [
  "color", "font-family", "font-size", "font-style", "font-weight", "font-variant", "font-stretch", "font-feature-settings",
  "font-variant-numeric", "line-height", "letter-spacing", "word-spacing", "text-align", "text-indent", "text-transform",
  "text-shadow", "white-space", "word-break", "overflow-wrap", "hyphens", "tab-size", "direction", "writing-mode",
  "visibility", "list-style-type", "list-style-position", "border-collapse", "border-spacing", "caption-side", "empty-cells",
] as const;

/** The `<input>` types drawn as buttons. */
const BUTTON_INPUTS = new Set(["submit", "button", "reset"]);

const SIDES = ["top", "right", "bottom", "left"] as const;

/** Properties that are not inherited: written when they differ from a plain `div`'s or `span`'s. */
const OWN = [
  "display", "position", "top", "right", "bottom", "left", "z-index", "float", "clear", "width", "height", "min-width",
  "min-height", "max-width", "max-height",
  ...SIDES.map((s) => `margin-${s}`), ...SIDES.map((s) => `padding-${s}`),
  ...SIDES.flatMap((s) => [`border-${s}-width`, `border-${s}-style`, `border-${s}-color`]),
  "border-top-left-radius", "border-top-right-radius", "border-bottom-right-radius", "border-bottom-left-radius",
  "outline-width", "outline-style", "outline-color", "outline-offset", "background-color", "background-image",
  "background-size", "background-position", "background-repeat", "background-clip", "box-shadow", "opacity",
  "overflow-x", "overflow-y", "flex-direction", "flex-wrap", "justify-content", "justify-items", "align-items",
  "align-content", "align-self", "justify-self", "flex-grow", "flex-shrink", "flex-basis", "order", "row-gap",
  "column-gap", "grid-template-columns", "grid-template-rows", "grid-template-areas", "grid-auto-flow",
  "grid-auto-columns", "grid-auto-rows", "grid-column-start", "grid-column-end", "grid-row-start", "grid-row-end",
  "vertical-align", "text-decoration-line", "text-decoration-color", "text-decoration-style", "text-decoration-thickness",
  "text-underline-offset", "text-overflow", "transform", "transform-origin", "filter", "backdrop-filter", "object-fit",
  "table-layout", "mix-blend-mode", "isolation", "aspect-ratio",
];

/** Elements dropped with all they hold. */
const DROPPED = "script, noscript, template, link, meta, base, title, head, style, param, source, track, colgroup, col, datalist";

/** Elements standing for something the frame cannot show: a box of their size, named. */
const STAND_INS: Readonly<Record<string, string>> = { iframe: "Embedded page", object: "Embedded object", embed: "Embedded object", video: "Video", audio: "Audio", canvas: "Canvas", picture: "Image" };

/** Attributes that load or act, removed before the page is laid out. */
const LOADING = new Set(["src", "srcset", "srcdoc", "href", "xlink:href", "action", "formaction", "poster", "data", "background", "ping", "manifest", "lowsrc", "dynsrc"]);

/** Output elements: everything else is a `div` or a `span`. */
const INLINE_DISPLAYS = new Set(["inline", "inline-block", "inline-flex", "inline-grid", "inline-table", "contents"]);

export interface PictureOptions {
  width: number;
  minHeight: number;
  theme: Theme;
}

interface Copier {
  doc: Document;
  defaults: Record<"div" | "span", CSSStyleDeclaration>;
  theme: Theme;
  count: number;
}

/** A style value with a link in it, which the shell would drop with the whole attribute. */
const linked = (value: string): boolean => /url\(|image-set\(|@import/i.test(value);

/** Adds `name:value` to a style's declarations, unless it is empty or links to something. */
function put(out: string[], name: string, value: string): void {
  if (value === "" || linked(value)) return;
  out.push(`${name}:${value}`);
}

/** An own property's value for the copy: a fixed or sticky box is drawn in the flow's terms. */
function ownValue(computed: CSSStyleDeclaration, name: string): string {
  const value = computed.getPropertyValue(name);
  if (name !== "position") return value;
  if (value === "fixed") return "absolute";
  return value === "sticky" ? "relative" : value;
}

function declarations(computed: CSSStyleDeclaration, parent: CSSStyleDeclaration | null, base: CSSStyleDeclaration, extra: Record<string, string> = {}): string {
  const out: string[] = [];
  for (const name of INHERITED) {
    const value = computed.getPropertyValue(name);
    if (parent?.getPropertyValue(name) !== value) put(out, name, value);
  }
  for (const name of OWN) {
    if (name in extra) continue;
    const value = ownValue(computed, name);
    if (value !== base.getPropertyValue(name)) put(out, name, value);
  }
  // Written on every element: the app's own sheet sets it on every `div` and `span`.
  put(out, "box-sizing", computed.getPropertyValue("box-sizing"));
  for (const [name, value] of Object.entries(extra)) put(out, name, value);
  return out.join(";");
}

/** The text of a `::before` or `::after`, or `null` when it draws none. */
function pseudoText(content: string): string | null {
  if (content === "none" || content === "normal" || content === "") return null;
  const m = /^"((?:[^"\\]|\\.)*)"$/s.exec(content);
  if (!m) return null;
  return (m[1] ?? "").replace(/\\([0-9a-f]{1,6})\s?/gi, (_, hex: string) => String.fromCodePoint(Number.parseInt(hex, 16))).replace(/\\(.)/g, "$1");
}

function outputTag(display: string): "div" | "span" {
  return INLINE_DISPLAYS.has(display) ? "span" : "div";
}

/** A box drawn instead of something the picture cannot hold: an image, a video, a frame. */
function standIn(c: Copier, computed: CSSStyleDeclaration, parent: CSSStyleDeclaration | null, label: string, rect: DOMRect): Element {
  const display = computed.display.startsWith("inline") ? "inline-flex" : "flex";
  const width = rect.width > 0 ? `${rect.width}px` : "160px";
  const height = rect.height > 0 ? `${rect.height}px` : "100px";
  const t = c.theme;
  const box = c.doc.createElementNS(XHTML, outputTag(display));
  box.setAttribute("style", declarations(computed, parent, c.defaults.div, {
    display, width, height, "align-items": "center", "justify-content": "center", overflow: "hidden",
    "background-color": t.surface2, "border-top": `1px dashed ${t.border}`, "border-right": `1px dashed ${t.border}`,
    "border-bottom": `1px dashed ${t.border}`, "border-left": `1px dashed ${t.border}`, color: t.muted, "font-size": "12px",
    "text-align": "center", "box-sizing": "border-box",
  }));
  box.textContent = label;
  return box;
}

/** The text a form control shows, and whether it is a placeholder. */
function controlText(el: Element): ControlText {
  if (el instanceof HTMLTextAreaElement) return valueOrPlaceholder(el.value, el.placeholder);
  if (el instanceof HTMLSelectElement) {
    const option = el.selectedOptions[0] ?? el.options[0];
    return { text: option?.text ?? "", placeholder: false };
  }
  if (el instanceof HTMLInputElement) return inputText(el);
  return { text: "", placeholder: false };
}

interface ControlText {
  text: string;
  placeholder: boolean;
}

function valueOrPlaceholder(value: string, placeholder: string): ControlText {
  return value === "" ? { text: placeholder, placeholder: true } : { text: value, placeholder: false };
}

/** What an `<input>` shows: its label for a button, bullets for a password, else its value. */
function inputText(el: HTMLInputElement): ControlText {
  const type = el.type;
  if (BUTTON_INPUTS.has(type)) return { text: el.value || (type === "reset" ? "Reset" : "Submit"), placeholder: false };
  if (type === "file") return { text: "Choose file   No file chosen", placeholder: false };
  const value = type === "password" ? "•".repeat(Math.min(el.value.length, 40)) : el.value;
  return valueOrPlaceholder(value, el.placeholder);
}

/** A range drawn as a bar filled up to its value. */
function rangeLook(el: HTMLInputElement, t: Theme): Record<string, string> {
  const min = Number(el.min);
  const max = Number(el.max);
  const share = max > min ? ((Number(el.value) - min) / (max - min)) * 100 : 50;
  return {
    "background-image": `linear-gradient(to right, ${t.accent} 0 ${share}%, ${t.border} ${share}% 100%)`,
    "background-size": "100% 4px",
    "background-repeat": "no-repeat",
    "background-position": "center",
  };
}

/** A colour input drawn as a swatch. */
function colorLook(el: HTMLInputElement, t: Theme): Record<string, string> {
  const line = `1px solid ${t.border}`;
  return { "background-color": el.value || "#000000", "border-top": line, "border-right": line, "border-bottom": line, "border-left": line, "border-radius": "3px" };
}

/** The mark inside a checked checkbox or radio button, none when it is not checked. */
function markOf(el: HTMLInputElement): string {
  if (!el.checked) return "";
  return el.type === "radio" ? "●" : "✓";
}

/**
 * The box of a checkbox or a radio button, at its own size in the middle of the space the page
 * gives it (a `width: 100%` reaches checkboxes too), as a browser draws it.
 */
function checkMark(c: Copier, el: HTMLInputElement, rect: DOMRect): Element {
  const t = c.theme;
  const on = el.checked;
  const round = el.type === "radio";
  const side = Math.min(20, Math.max(12, Math.min(rect.width || 13, rect.height || 13)));
  const box = c.doc.createElementNS(XHTML, "span");
  const line = `1px solid ${on ? t.accent : t.muted}`;
  box.setAttribute("style", [
    "display:inline-flex", "align-items:center", "justify-content:center", "box-sizing:border-box", "flex:none",
    `width:${side}px`, `height:${side}px`, `border-top:${line}`, `border-right:${line}`, `border-bottom:${line}`, `border-left:${line}`,
    `border-radius:${round ? "50%" : "3px"}`, `background-color:${on && !round ? t.accent : t.surface}`,
    `color:${round ? t.accent : t.onAccent}`, `font-size:${side - 4}px`, "line-height:1", "font-weight:700",
  ].join(";"));
  box.textContent = markOf(el);
  return box;
}

/** A checkbox, a radio button, a range or a colour: drawn by hand, as their look is the system's. */
function toggleLike(c: Copier, el: HTMLInputElement, computed: CSSStyleDeclaration, parent: CSSStyleDeclaration | null, rect: DOMRect): Element {
  const t = c.theme;
  const span = c.doc.createElementNS(XHTML, "span");
  const size = `${Math.max(rect.width, 12)}px`;
  const tall = `${Math.max(rect.height, 12)}px`;
  // A browser draws these itself, over the page's border, padding and fill: none of them is kept.
  const extra: Record<string, string> = {
    display: "inline-flex", "align-items": "center", "justify-content": "center", width: size, height: tall, "box-sizing": "border-box",
    padding: "0", "border-top": "0", "border-right": "0", "border-bottom": "0", "border-left": "0", "background-color": "transparent", "box-shadow": "none",
  };
  if (el.type === "range") Object.assign(extra, rangeLook(el, t));
  else if (el.type === "color") Object.assign(extra, colorLook(el, t));
  else span.appendChild(checkMark(c, el, rect));
  span.setAttribute("style", declarations(computed, parent, c.defaults.span, extra));
  return span;
}

/**
 * An inline `<svg>` of the page, kept as SVG with its paint written on each shape. Its shapes count
 * toward `MAX_ELEMENTS` like any element: past the cap it is a named box, neither cloned nor styled.
 */
function svgCopy(c: Copier, el: SVGSVGElement, computed: CSSStyleDeclaration, parent: CSSStyleDeclaration | null, rect: DOMRect): Element {
  const shapes = el.querySelectorAll("*");
  if (!admit(c, shapes.length)) return standIn(c, computed, parent, "Picture", rect);
  const copy = el.cloneNode(true) as SVGSVGElement;
  const from = [el, ...shapes];
  const to = [copy, ...copy.querySelectorAll("*")];
  from.forEach((node, i) => {
    const target = to[i];
    if (!target) return;
    const s = getComputedStyle(node);
    const paint = ["fill", "stroke", "stroke-width", "stroke-linecap", "stroke-linejoin", "opacity", "fill-opacity", "stroke-opacity"]
      .map((p) => [p, s.getPropertyValue(p)] as const)
      .filter(([, v]) => v !== "" && !linked(v))
      .map(([p, v]) => `${p}:${v}`);
    target.removeAttribute("class");
    target.setAttribute("style", paint.join(";"));
  });
  copy.setAttribute("width", String(rect.width));
  copy.setAttribute("height", String(rect.height));
  copy.setAttribute("style", `${declarations(computed, parent, c.defaults.span)};${copy.getAttribute("style") ?? ""}`);
  return copy;
}

function pseudo(c: Copier, el: Element, which: "::before" | "::after", parent: CSSStyleDeclaration): Element | null {
  const computed = getComputedStyle(el, which);
  const text = pseudoText(computed.content);
  if (text === null || computed.display === "none") return null;
  const span = c.doc.createElementNS(XHTML, outputTag(computed.display));
  span.setAttribute("style", declarations(computed, parent, c.defaults[outputTag(computed.display)]));
  span.textContent = text;
  return span;
}

/** The copy of an element drawn as a stand-in, a toggle or nothing; `undefined` when it is drawn as itself. */
function specialCopy(c: Copier, el: Element, computed: CSSStyleDeclaration, parent: CSSStyleDeclaration | null): Node | null | undefined {
  const rect = el.getBoundingClientRect();
  if (el instanceof SVGSVGElement) return svgCopy(c, el, computed, parent, rect);
  if (el.namespaceURI !== XHTML) return null;
  const standing = STAND_INS[el.localName];
  if (standing !== undefined) return standIn(c, computed, parent, standing, rect);
  if (el instanceof HTMLImageElement) return standIn(c, computed, parent, el.alt !== "" ? `Image: ${el.alt}` : "Image", rect);
  if (el instanceof HTMLInputElement) {
    if (el.type === "hidden") return null;
    if (["checkbox", "radio", "range", "color"].includes(el.type)) return toggleLike(c, el, computed, parent, rect);
  }
  return undefined;
}

/** Copies `el` and what it holds; `null` for what draws nothing. `parent` is `null` for the root, which writes every inherited property. */
function copy(c: Copier, el: Element, parent: CSSStyleDeclaration | null): Node | null {
  if (!admit(c, 1)) return null;
  const computed = getComputedStyle(el);
  if (computed.display === "none") return null;
  const special = specialCopy(c, el, computed, parent);
  if (special !== undefined) return special;
  if (el.localName === "br") return c.doc.createElementNS(XHTML, "br");
  const control = isControl(el);
  const display = computed.display;
  const extra = control ? controlLayout(el, display) : {};
  const tag = outputTag(extra.display ?? display);
  const out = c.doc.createElementNS(XHTML, tag);
  out.setAttribute("style", declarations(computed, parent, c.defaults[tag], extra));
  if (control && !(el instanceof HTMLButtonElement)) return fillControl(c, el, out);
  const before = pseudo(c, el, "::before", computed);
  if (before) out.appendChild(before);
  copyChildren(c, el, out, computed);
  const after = pseudo(c, el, "::after", computed);
  if (after) out.appendChild(after);
  return out;
}

const isControl = (el: Element): boolean =>
  el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement || el instanceof HTMLSelectElement || el instanceof HTMLButtonElement;

/** A control centres what it shows; a `div` would put it at the top. */
function controlLayout(el: Element, display: string): Record<string, string> {
  const extra: Record<string, string> = {};
  if (display === "inline-block" || display === "block" || display === "inline") {
    const button = el instanceof HTMLButtonElement || (el instanceof HTMLInputElement && BUTTON_INPUTS.has(el.type));
    extra.display = display === "block" ? "flex" : "inline-flex";
    extra["align-items"] = el instanceof HTMLTextAreaElement ? "flex-start" : "center";
    extra["justify-content"] = button ? "center" : "flex-start";
  }
  extra.overflow = "hidden";
  if (el instanceof HTMLInputElement || el instanceof HTMLSelectElement) extra["white-space"] = "pre";
  return extra;
}

/** What a control shows, written into its copy: the options of a list, or its text and a caret. */
function fillControl(c: Copier, el: Element, out: Element): Element {
  const shown = controlText(el);
  if (el instanceof HTMLSelectElement && (el.multiple || el.size > 1)) {
    for (const option of Array.from(el.options).slice(0, 50)) {
      const row = c.doc.createElementNS(XHTML, "div");
      if (option.selected) row.setAttribute("style", `background-color:${c.theme.accentSoft}`);
      row.textContent = option.text;
      out.appendChild(row);
    }
    out.setAttribute("style", `${out.getAttribute("style") ?? ""};flex-direction:column;align-items:stretch`);
    return out;
  }
  const text = c.doc.createElementNS(XHTML, "span");
  if (shown.placeholder) text.setAttribute("style", `color:${getComputedStyle(el, "::placeholder").color || c.theme.muted}`);
  text.textContent = shown.text;
  out.appendChild(text);
  if (el instanceof HTMLSelectElement) {
    const caret = c.doc.createElementNS(XHTML, "span");
    caret.setAttribute("style", "margin-left:auto;padding-left:8px;opacity:0.7");
    caret.textContent = "▾";
    out.appendChild(caret);
  }
  return out;
}

function copyChildren(c: Copier, el: Element, out: Element, computed: CSSStyleDeclaration): void {
  for (const child of Array.from(el.childNodes)) {
    if (child.nodeType === Node.TEXT_NODE) out.appendChild(c.doc.createTextNode(child.textContent ?? ""));
    else if (child instanceof Element) {
      const copied = copy(c, child, computed);
      if (copied) out.appendChild(copied);
    }
  }
}

/**
 * What an image shows while it is laid out: a blank picture of 160×100 written in the page, so the
 * page's sizes apply to it as to the real one (an image with no source is laid out as its alt
 * text). The frame may show `data:` images and nothing else; the copy shows a named box instead.
 */
const BLANK_IMAGE = "data:image/svg+xml,%3Csvg%20xmlns%3D%22http%3A%2F%2Fwww.w3.org%2F2000%2Fsvg%22%20width%3D%22160%22%20height%3D%22100%22%2F%3E";

/** How long the blank images may take to be ready, in milliseconds. */
const IMAGE_WAIT = 1500;

/** Removes an attribute that loads or acts: a handler, a source, a link. */
function stripAttribute(el: Element, attr: Attr): void {
  const name = attr.name.toLowerCase();
  if (name.startsWith("on")) {
    el.removeAttribute(attr.name);
    return;
  }
  if (!LOADING.has(name)) return;
  // A fragment stays (an SVG's `<use href="#id">`); a link stays a link, pointing nowhere, so `:link` styles apply.
  if ((name === "href" || name === "xlink:href") && attr.value.trim().startsWith("#")) return;
  if (name === "href" && (el.localName === "a" || el.localName === "area")) el.setAttribute("href", "#");
  else el.removeAttribute(attr.name);
}

/** The page parsed where nothing runs, with what loads or acts taken out. */
export function inertPage(html: string): Document {
  const page = new DOMParser().parseFromString(html, "text/html");
  for (const el of Array.from(page.querySelectorAll(Object.keys(STAND_INS).join(", ")))) {
    // Kept, emptied: drawn as a named box of their size.
    el.replaceChildren();
  }
  for (const el of Array.from(page.querySelectorAll("*"))) {
    for (const attr of Array.from(el.attributes)) stripAttribute(el, attr);
  }
  for (const img of Array.from(page.querySelectorAll("img"))) img.setAttribute("src", BLANK_IMAGE);
  sanitizePage(page);
  return page;
}

/** The page's style sheets' text: every `<style>`, wherever it stands. */
function sheetsOf(page: Document): string[] {
  return Array.from(page.querySelectorAll("style")).map((s) => stripCssUrls(s.textContent ?? ""));
}

/** The page's images ready to be measured, or the wait over. */
async function imagesReady(root: ParentNode): Promise<void> {
  const images = Array.from(root.querySelectorAll("img"));
  if (images.length === 0) return;
  const decoded = Promise.all(images.map((img) => img.decode().catch(() => undefined)));
  await Promise.race([decoded, new Promise((done) => setTimeout(done, IMAGE_WAIT))]);
}

/** Draws `html` and answers the SVG text. */
export async function htmlPicture(html: string, options: PictureOptions): Promise<string> {
  const page = inertPage(html);
  const sheets = sheetsOf(page);
  for (const el of Array.from(page.querySelectorAll(DROPPED))) el.remove();
  const t = options.theme;
  const host = document.createElement("div");
  host.setAttribute("style", `position:absolute;left:0;top:0;width:${options.width}px;contain:layout style`);
  document.body.appendChild(host);
  const cleanup: (() => void)[] = [() => host.remove()];
  try {
    const shadow = host.attachShadow({ mode: "open" });
    const base = new CSSStyleSheet();
    base.replaceSync(
      // `flow-root`: a child's margin stays inside, as in the copy, whose root clips: both measure the same.
      `.${HTML_CLASS}{display:flow-root;color:${t.text};font-family:${t.font};font-size:14px;line-height:1.45;background:${t.surface};}` +
        `.${BODY_CLASS}{display:block;margin:0;min-height:${options.minHeight}px;}`,
    );
    shadow.adoptedStyleSheets = [base, mockupSheet(sheets, { width: options.width, height: options.minHeight || 800, dark: t.dark })];
    const htmlBox = document.createElement("div");
    htmlBox.className = HTML_CLASS;
    const body = document.createElement("div");
    body.className = BODY_CLASS;
    for (const attr of ["style", "class", "id"]) {
      const value = page.body.getAttribute(attr);
      if (value === null) continue;
      if (attr === "class") body.className = `${BODY_CLASS} ${value}`;
      else body.setAttribute(attr, value);
    }
    const rootStyle = page.documentElement.getAttribute("style");
    if (rootStyle !== null) htmlBox.setAttribute("style", rootStyle);
    body.append(...Array.from(page.body.childNodes).map((n) => document.importNode(n, true)));
    htmlBox.appendChild(body);
    shadow.appendChild(htmlBox);
    await imagesReady(htmlBox);

    // What a plain `div` and `span` get, measured in a shadow root of their own: the page's sheets
    // (a `div { … }` rule) must not reach them, or what they set would be taken for a default.
    const clean = document.createElement("div");
    clean.setAttribute("style", "position:absolute;left:0;top:0");
    document.body.appendChild(clean);
    cleanup.push(() => clean.remove());
    const reference = document.createElement("div");
    const span = document.createElement("span");
    reference.appendChild(span);
    clean.attachShadow({ mode: "open" }).appendChild(reference);
    const c: Copier = { doc: document, defaults: { div: getComputedStyle(reference), span: getComputedStyle(span) }, theme: t, count: 0 };

    const width = pictureWidth(options.width, htmlBox.scrollWidth);
    const height = pictureHeight(options.minHeight, htmlBox.scrollHeight, htmlBox.getBoundingClientRect().height);
    const copied = copy(c, htmlBox, null) as Element | null;
    const root = document.createElementNS(XHTML, "div");
    const rootDecl = copied?.getAttribute("style") ?? "";
    root.setAttribute("style", `${rootDecl};position:relative;overflow:hidden;width:${width}px;height:${height}px;margin:0`);
    if (copied) root.append(...Array.from(copied.childNodes));

    const svg = document.createElementNS(SVG, "svg");
    svg.setAttribute("xmlns", SVG);
    svg.setAttribute("width", String(width));
    svg.setAttribute("height", String(height));
    svg.setAttribute("viewBox", `0 0 ${width} ${height}`);
    const object = document.createElementNS(SVG, "foreignObject");
    object.setAttribute("x", "0");
    object.setAttribute("y", "0");
    object.setAttribute("width", String(width));
    object.setAttribute("height", String(height));
    object.appendChild(root);
    svg.appendChild(object);
    const text = new XMLSerializer().serializeToString(svg);
    return c.count > MAX_ELEMENTS ? text.replace("</svg>", `<text x="8" y="${height - 8}" font-size="12" fill="${t.danger}">Cut: more than ${MAX_ELEMENTS} elements.</text></svg>`) : text;
  } finally {
    for (const undo of cleanup) undo();
  }
}

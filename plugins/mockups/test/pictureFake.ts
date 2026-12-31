// A stand-in for the browser's layout, so picture.ts runs in jsdom, which has none. A computed
// style is read from the element's own `style` attribute (and the paint attributes of an SVG shape),
// inherited properties walk up to the parent, and the box of an element is its `data-w` by `data-h`.
// What `::before`, `::after` and `::placeholder` hold is set by the test, by the element's id.

import { afterEach, beforeEach, vi } from "vitest";
import { htmlPicture } from "../frame/picture.ts";
import { themeOf } from "../frame/theme.ts";

export const theme = themeOf(undefined);

interface PseudoStyle { content?: string; display?: string; color?: string }

export const fake = {
  /** `#id::before` and the like: the pseudo-element's style. */
  pseudos: {} as Record<string, PseudoStyle>,
  /** The id of an element whose style cannot be read: the layout throws. */
  throwOn: "",
  scroll: { width: 0, height: 0 },
  decode: (): Promise<void> => Promise.resolve(),
};

const INHERITED = new Set(["color", "font-family", "font-size", "font-style", "font-weight", "line-height", "text-align", "visibility", "white-space", "letter-spacing", "text-transform"]);
const PAINT = new Set(["fill", "stroke", "stroke-width", "stroke-linecap", "stroke-linejoin", "opacity", "fill-opacity", "stroke-opacity"]);
const BLOCKS = new Set(["div", "p", "body", "section", "ul", "ol", "li", "h1", "h2", "h3", "form", "pre", "header", "footer", "main", "nav", "table", "fieldset"]);
const INLINE_BLOCKS = new Set(["button", "select", "textarea", "input"]);

const parsedStyles = new WeakMap<Element, { attr: string; map: Map<string, string> }>();

function inline(el: Element): Map<string, string> {
  const attr = el.getAttribute("style") ?? "";
  const known = parsedStyles.get(el);
  if (known?.attr === attr) return known.map;
  const map = new Map<string, string>();
  for (const part of attr.split(";")) {
    const i = part.indexOf(":");
    if (i > 0) map.set(part.slice(0, i).trim(), part.slice(i + 1).trim());
  }
  parsedStyles.set(el, { attr, map });
  return map;
}

function parentOf(el: Element): Element | null {
  if (el.parentElement) return el.parentElement;
  const root = el.getRootNode();
  return root instanceof ShadowRoot ? root.host : null;
}

function lookup(el: Element, prop: string): string {
  const own = inline(el).get(prop);
  if (own !== undefined) return own;
  if (prop === "display") return BLOCKS.has(el.localName) ? "block" : INLINE_BLOCKS.has(el.localName) ? "inline-block" : "inline";
  if (prop === "box-sizing") return "border-box";
  if (PAINT.has(prop)) return el.getAttribute(prop) ?? "";
  if (INHERITED.has(prop)) {
    const up = parentOf(el);
    return up ? lookup(up, prop) : "";
  }
  return "";
}

function styleOf(el: Element, pseudo?: string): CSSStyleDeclaration {
  if (fake.throwOn !== "" && el.id === fake.throwOn) throw new Error("layout failed");
  if (pseudo !== undefined) {
    const p = fake.pseudos[`${el.id}${pseudo}`] ?? {};
    const value = (name: string): string => (name === "color" ? (p.color ?? "") : name === "display" ? (p.display ?? "inline") : "");
    return { content: p.content ?? "none", display: value("display"), color: value("color"), getPropertyValue: value } as unknown as CSSStyleDeclaration;
  }
  return { display: lookup(el, "display"), content: "none", color: lookup(el, "color"), getPropertyValue: (name: string) => lookup(el, name) } as unknown as CSSStyleDeclaration;
}

/** Puts the stand-ins in place before each test, and takes them out after it. */
export function useFakeLayout(): void {
  beforeEach(() => {
    fake.pseudos = {};
    fake.throwOn = "";
    fake.scroll = { width: 0, height: 0 };
    fake.decode = () => Promise.resolve();
    vi.stubGlobal("getComputedStyle", styleOf);
    vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
      const width = Number(this.getAttribute("data-w") ?? 0);
      const height = Number(this.getAttribute("data-h") ?? 0);
      return { x: 0, y: 0, left: 0, top: 0, right: width, bottom: height, width, height, toJSON: () => ({}) };
    });
    vi.spyOn(Element.prototype, "scrollWidth", "get").mockImplementation(() => fake.scroll.width);
    vi.spyOn(Element.prototype, "scrollHeight", "get").mockImplementation(() => fake.scroll.height);
    Object.defineProperty(HTMLImageElement.prototype, "decode", { configurable: true, writable: true, value: () => fake.decode() });
  });
  afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
    vi.useRealTimers();
    Reflect.deleteProperty(HTMLImageElement.prototype, "decode");
    document.body.innerHTML = "";
  });
}

export interface Drawn {
  text: string;
  doc: Document;
  /** The picture's root `div`, inside the `foreignObject`. */
  root: Element;
  /** What the page's `<body>` became: the root's one child. */
  body: Element;
}

/** The answer as a document. jsdom's serializer writes `xmlns` twice on the root (the code sets it too, a browser writes it once), which no XML parser reads. */
export function parsed(text: string): Document {
  const twice = 'xmlns="http://www.w3.org/2000/svg" xmlns="http://www.w3.org/2000/svg"';
  return new DOMParser().parseFromString(text.replace(twice, 'xmlns="http://www.w3.org/2000/svg"'), "image/svg+xml");
}

export async function draw(html: string, options: { width?: number; minHeight?: number } = {}): Promise<Drawn> {
  const text = await htmlPicture(html, { width: options.width ?? 400, minHeight: options.minHeight ?? 100, theme });
  const doc = parsed(text);
  const root = doc.querySelector("foreignObject > div");
  const body = root?.firstElementChild;
  if (!root || !body) throw new Error(`no picture drawn: ${text}`);
  return { text, doc, root, body };
}

export const styleAttr = (el: Element | null | undefined): string => el?.getAttribute("style") ?? "";

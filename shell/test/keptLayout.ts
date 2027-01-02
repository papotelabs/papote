// A layout for jsdom, which lays nothing out, for the kept scroll of the library's parts
// (ui/lib/keptScroll.ts): every element is a 100 × 100 px box whose content is `content` px tall,
// and keeps the offsets set on it. `scrollBy` moves a box as the person would, and says so.

const places = new WeakMap<Element, { top: number; left: number }>();
const placeOf = (el: Element) => {
  let p = places.get(el);
  if (!p) {
    p = { top: 0, left: 0 };
    places.set(el, p);
  }
  return p;
};

const SIZES = ["clientHeight", "clientWidth", "scrollHeight", "scrollWidth", "scrollTop", "scrollLeft"] as const;

/** Lays every element out as said above; answers what takes the layout back. */
export function stubLayout(content = 1000): () => void {
  const proto = HTMLElement.prototype;
  const define = (name: (typeof SIZES)[number], get: (el: HTMLElement) => number, set?: (el: HTMLElement, v: number) => void) => {
    Object.defineProperty(proto, name, {
      configurable: true,
      get(this: HTMLElement) { return get(this); },
      set: set && function (this: HTMLElement, v: number) { set(this, v); },
    });
  };
  define("clientHeight", () => 100);
  define("clientWidth", () => 100);
  define("scrollHeight", () => content);
  define("scrollWidth", () => 100);
  define("scrollTop", (el) => placeOf(el).top, (el, v) => { placeOf(el).top = Math.max(0, Math.min(v, content - 100)); });
  define("scrollLeft", (el) => placeOf(el).left, (el, v) => { placeOf(el).left = Math.max(0, Math.min(v, 0)); });
  return () => { for (const name of SIZES) Reflect.deleteProperty(proto, name); };
}

/** Scrolls `el` to `top` as the person does: a wheel, then the move and its `scroll` event. */
export function scrollBy(el: Element, top: number): void {
  el.dispatchEvent(new WheelEvent("wheel"));
  el.scrollTop = top;
  el.dispatchEvent(new Event("scroll"));
}

/** The kept element keys written so far (after `pagehide` for a continuous value). */
export function keptKeys(): string[] {
  window.dispatchEvent(new Event("pagehide"));
  return Object.keys(localStorage).filter((k) => k.startsWith("papote.ui.element")).sort();
}

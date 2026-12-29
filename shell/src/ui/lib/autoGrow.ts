// A text area that grows with its text from its rows up to a share of the window's height, then
// scrolls, and shrinks back as text goes (TextArea's `grow`). Measured on a hidden copy beside it,
// not with `field-sizing` (WebKitGTK and older WebKit lack it), and never by collapsing the box
// itself, which would move the scroll of what sits above it. A height the person dragged by its
// corner wins until the share changes.

import { createEffect, onCleanup } from "solid-js";

/** The box's height for text `content` px tall: at least its rows, at most `max`. */
export function grownHeight(content: number, rows: number, line: number, frame: number, max: number): number {
  const least = rows * line + frame;
  return Math.round(Math.min(Math.max(least, max), Math.max(least, content)));
}

const px = (value: string): number => Number.parseFloat(value) || 0;

/** A copy that takes no part in the page: no name, no id, never focused nor read, as wide as `el`. */
function mirrorOf(el: HTMLTextAreaElement): HTMLTextAreaElement {
  const m = el.cloneNode(false) as HTMLTextAreaElement;
  for (const a of Array.from(m.attributes)) if (/^(id|name|required|autofocus|aria-|data-)/u.test(a.name)) m.removeAttribute(a.name);
  m.disabled = true;
  m.tabIndex = -1;
  m.spellcheck = false;
  m.setAttribute("aria-hidden", "true");
  m.style.cssText = "position:absolute;visibility:hidden;pointer-events:none;block-size:0;min-block-size:0;max-block-size:none;overflow:hidden";
  el.after(m);
  return m;
}

/** Sizes `el` to its text while `share()` is a number; with none, its height is the page's again. */
export function autoGrow(el: HTMLTextAreaElement, share: () => number | undefined, value: () => string | undefined): void {
  let mirror: HTMLTextAreaElement | undefined;
  /** The height last set here: another one means the person dragged the corner. */
  let set: string | null = null;
  let queued = false;
  const fit = () => {
    queued = false;
    const cap = share();
    if (cap === undefined || !el.isConnected) {
      if (set !== null) el.style.removeProperty("height");
      set = null;
      return;
    }
    // Dragged by the person, or not laid out (a hidden panel: its size change brings it back here).
    if ((set !== null && el.style.height !== set) || el.offsetWidth === 0) return;
    mirror ??= mirrorOf(el);
    mirror.style.inlineSize = `${el.offsetWidth}px`;
    mirror.value = el.value;
    const css = getComputedStyle(el);
    const line = px(css.lineHeight) || px(css.fontSize) * 1.2;
    const frame = px(css.paddingTop) + px(css.paddingBottom) + px(css.borderTopWidth) + px(css.borderBottomWidth);
    const content = mirror.scrollHeight + px(css.borderTopWidth) + px(css.borderBottomWidth);
    set = `${grownHeight(content, el.rows, line, frame, window.innerHeight * cap)}px`;
    el.style.height = set;
  };
  const soon = () => {
    if (queued) return;
    queued = true;
    queueMicrotask(fit);
  };
  // A new share (the splitter's height dropped) starts afresh, the person's drag forgotten.
  createEffect(() => { share(); set = el.style.height === "" ? null : el.style.height; soon(); });
  createEffect(() => { value(); soon(); });
  el.addEventListener("input", fit);
  // A new width (the panel resized) wraps the text anew. A page without the observer (a test's) skips it.
  const resized = typeof ResizeObserver === "function" ? new ResizeObserver(soon) : undefined;
  resized?.observe(el);
  window.addEventListener("resize", soon);
  onCleanup(() => {
    resized?.disconnect();
    window.removeEventListener("resize", soon);
    el.removeEventListener("input", fit);
    mirror?.remove();
  });
}

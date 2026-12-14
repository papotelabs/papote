// The text of an element as the person reads it (`innerText`: the lines and blank lines of what is
// drawn), without the controls drawn among it. A control marks itself with `data-not-text` (a code
// block's copy button and its status, MarkdownTree.tsx): its words are for a screen reader, which
// still gets them, and are no part of the text a copy takes.

/** Marks an element drawn among a text that is no part of it (written `data-not-text=""` in MarkdownTree.tsx). */
export const NOT_TEXT = "data-not-text";

/**
 * `el`'s text as shown, less what {@link NOT_TEXT} marks in it. The marked elements are taken out
 * of the drawing for the read alone and put back before the browser draws again: nothing is seen,
 * and a clone would not do, since an element that is not drawn has no lines to read.
 */
export function shownText(el: HTMLElement): string {
  const marked = Array.from(el.querySelectorAll<HTMLElement>(`[${NOT_TEXT}]`));
  if (marked.length === 0) return el.innerText;
  const before = marked.map((m) => ({ style: m.getAttribute("style"), value: m.style.getPropertyValue("display"), priority: m.style.getPropertyPriority("display") }));
  for (const m of marked) m.style.setProperty("display", "none", "important");
  try {
    return el.innerText;
  } finally {
    marked.forEach((m, i) => {
      const was = before[i];
      if (was === undefined || was.style === null) m.removeAttribute("style");
      else m.style.setProperty("display", was.value, was.priority);
    });
  }
}

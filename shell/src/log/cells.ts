// How many terminal cells a line's text takes (wiki: Log widget, "ANSI colours"): tab stops at 8
// columns, wide characters (East Asian wide and fullwidth, emoji) two cells, a grapheme cluster
// (`Intl.Segmenter`) one character. Used to estimate a wrapped row's height. Pure.

export const TAB_STOP = 8;

let segmenter: Intl.Segmenter | null = null;

/** Whether the character starting `cluster` takes two cells. */
function wide(cluster: string): boolean {
  const cp = cluster.codePointAt(0) ?? 0;
  if (cluster.length > 2 || /\p{Extended_Pictographic}/u.test(cluster)) return true;
  return (
    (cp >= 0x1100 && cp <= 0x115f) ||
    (cp >= 0x2e80 && cp <= 0x303e) ||
    (cp >= 0x3041 && cp <= 0x33ff) ||
    (cp >= 0x3400 && cp <= 0x4dbf) ||
    (cp >= 0x4e00 && cp <= 0x9fff) ||
    (cp >= 0xa000 && cp <= 0xa4cf) ||
    (cp >= 0xac00 && cp <= 0xd7a3) ||
    (cp >= 0xf900 && cp <= 0xfaff) ||
    (cp >= 0xfe30 && cp <= 0xfe4f) ||
    (cp >= 0xff00 && cp <= 0xff60) ||
    (cp >= 0xffe0 && cp <= 0xffe6) ||
    (cp >= 0x20000 && cp <= 0x3fffd)
  );
}

/** The cells `text` takes (no escapes in it). */
export function cellWidth(text: string): number {
  let cells = 0;
  // ASCII, the common case: one cell a character, tabs to the next stop.
  if (/^[\x20-\x7e\t]*$/.test(text)) {
    if (!text.includes("\t")) return text.length;
    for (const ch of text) cells = ch === "\t" ? cells + TAB_STOP - (cells % TAB_STOP) : cells + 1;
    return cells;
  }
  segmenter ??= new Intl.Segmenter(undefined, { granularity: "grapheme" });
  for (const { segment } of segmenter.segment(text)) {
    if (segment === "\t") cells += TAB_STOP - (cells % TAB_STOP);
    else cells += wide(segment) ? 2 : 1;
  }
  return cells;
}

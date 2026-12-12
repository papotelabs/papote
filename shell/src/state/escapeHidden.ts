// Characters a person cannot see, or that reorder what is shown (bidi controls), written as
// `\u{XXXX}` so a value shown for approval reads as the bytes that will be approved. The core
// escapes a confirmation card's action and details the same way (card_text.rs).

/** C0 and C1 controls, zero-width characters and marks, bidi embeddings, overrides and isolates, the BOM. */
const HIDDEN: readonly (readonly [number, number])[] = [
  [0x0000, 0x001f],
  [0x007f, 0x009f],
  [0x200b, 0x200f],
  [0x202a, 0x202e],
  [0x2060, 0x2069],
  [0xfeff, 0xfeff],
];

const isHidden = (code: number) => HIDDEN.some(([from, to]) => code >= from && code <= to);

/** `text` with each hidden or reordering character written as `\u{XXXX}`. */
export function escapeHidden(text: string): string {
  let out = "";
  for (const c of text) {
    const code = c.codePointAt(0) ?? 0;
    out += isHidden(code) ? String.raw`\u{${code.toString(16).toUpperCase().padStart(4, "0")}}` : c;
  }
  return out;
}

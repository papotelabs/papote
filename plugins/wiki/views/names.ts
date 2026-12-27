// How the tab reads a page name as the backend does (`Doc::try_new`: Rust's `str::trim`, then
// `chars().count()`), and how a toast shows one.

/** Rust's `char::is_whitespace`: the Unicode White_Space property. JavaScript's `trim` differs (it also trims U+FEFF, and not U+0085). */
function isWhitespace(code: number): boolean {
  return (
    (code >= 0x09 && code <= 0x0d) ||
    code === 0x20 ||
    code === 0x85 ||
    code === 0xa0 ||
    code === 0x1680 ||
    (code >= 0x2000 && code <= 0x200a) ||
    code === 0x2028 ||
    code === 0x2029 ||
    code === 0x202f ||
    code === 0x205f ||
    code === 0x3000
  );
}

/** `text` trimmed as Rust's `str::trim` does (one pass from each end, so a long run of spaces costs no more). */
export function rustTrim(text: string): string {
  let start = 0;
  let end = text.length;
  while (start < end && isWhitespace(text.charCodeAt(start))) start += 1;
  while (end > start && isWhitespace(text.charCodeAt(end - 1))) end -= 1;
  return text.slice(start, end);
}

/** How many characters (Unicode code points, as Rust's `chars().count()`) the backend counts in the name `name` once trimmed. */
export function nameLength(name: string): number {
  return [...rustTrim(name)].length;
}

/** A name as a toast shows it: cut after 40 characters, so a long one never fills the toast. */
export function shortName(name: string): string {
  const chars = [...name];
  return chars.length > 40 ? `${chars.slice(0, 40).join("")}…` : name;
}

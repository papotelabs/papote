/** `text` without the run of `char` (one character) at its end; linear, where `/x+$/` backtracks on a long run followed by something else. */
export function withoutTrailing(text: string, char: string): string {
  let end = text.length;
  while (end > 0 && text[end - 1] === char) end -= 1;
  return end === text.length ? text : text.slice(0, end);
}

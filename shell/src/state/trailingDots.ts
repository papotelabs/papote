/** `text` without the full stops that end it. A loop, not `/\.+$/`: that one is quadratic on a long run of dots followed by something else. */
export function withoutTrailingDots(text: string): string {
  let end = text.length;
  while (end > 0 && text[end - 1] === ".") end -= 1;
  return text.slice(0, end);
}

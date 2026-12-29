// Runs of one character at the ends of a text, counted with a loop: what `/x+$/` and `/^x+/`
// would match, without a regular expression whose retries from each position make a long run of
// `x` followed by something else cost the square of its length.

/** How many `char` (one UTF-16 unit) begin `text`. */
export function leadingRun(text: string, char: string): number {
  let n = 0;
  while (n < text.length && text[n] === char) n++;
  return n;
}

/** How many `char` (one UTF-16 unit) end `text`. */
export function trailingRun(text: string, char: string): number {
  let n = 0;
  while (n < text.length && text[text.length - 1 - n] === char) n++;
  return n;
}

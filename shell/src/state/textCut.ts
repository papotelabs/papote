// A text cut to one line of a given length: what a toast, a desktop notification and a pushed
// notification show. Pure and on its own, so the push service worker (src/push/) takes it without
// the notification preferences' store.

/** How long a workspace name may be inside a sentence before it is cut: the top bar's ellipsis, for words. */
export const NAME_IN_TEXT = 40;

/** A workspace name as a sentence shows it: one line, cut with an ellipsis past `NAME_IN_TEXT` characters. */
export function cutName(name: string): string {
  return cutText(name, NAME_IN_TEXT);
}

/** A text cut to `max` characters on one line, with an ellipsis when cut. */
export function cutText(text: string, max: number): string {
  const line = text.replace(/\s+/g, " ").trim();
  if (line.length <= max) return line;
  const chars = Array.from(line);
  return chars.length <= max ? line : `${chars.slice(0, max - 1).join("").trimEnd()}…`;
}

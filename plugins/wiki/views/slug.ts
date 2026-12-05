// A heading's anchor. Kept in step with the shell's `headingSlug` (shell/src/state/markdownLinks.ts),
// which makes the anchors `ui-markdown` scrolls to: the same rule, character for character, so a link
// to a heading lands where the shell drew it. Change both together.

/**
 * A heading's anchor, as GitHub makes it: lowercase, punctuation dropped, spaces as `-`, cut to 200
 * characters. A second heading of the same text gets `-1`, a third `-2`; `seen` keeps the count for
 * one document. Slugging an anchor again gives it back.
 */
export function headingSlug(text: string, seen: Map<string, number>): string {
  const base = text
    .trim()
    .toLowerCase()
    .replace(/[^\p{L}\p{M}\p{N}\p{Pc} -]/gu, "")
    .replaceAll(" ", "-")
    .slice(0, 200);
  const count = seen.get(base);
  seen.set(base, (count ?? -1) + 1);
  return count === undefined ? base : `${base}-${count + 1}`;
}

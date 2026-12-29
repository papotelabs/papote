// The punctuation that touches a link chip, kept on the chip's line: a line may break on either
// side of a chip's box, which left "(" before it or ")." after it alone on a line. What is written
// against a chip, up to the first space, letter or digit, is taken off the neighbouring text and
// drawn with the chip in one run (ui/links/GluedChip.tsx). No character is added. Pure.

/** A chip with the punctuation written against it: `before` it, then `after` it. */
export interface Glued<C> {
  t: "glued";
  before: string;
  chip: C;
  after: string;
}

interface TextNode {
  t: "text";
  value: string;
}

/** Most characters taken on one side: a long run of symbols is no punctuation of the chip's. */
export const MAX_GLUE = 8;

const PUNCTUATION = String.raw`[\p{P}\p{S}]`;
const TRAILING = new RegExp(`${PUNCTUATION}{1,${String(MAX_GLUE)}}$`, "u");
const LEADING = new RegExp(`^${PUNCTUATION}{1,${String(MAX_GLUE)}}`, "u");

/** The punctuation `text` ends with, which touches what follows it; "" after a space, a letter or a digit. */
export function trailingPunctuation(text: string): string {
  return TRAILING.exec(text.slice(-2 * MAX_GLUE))?.[0] ?? "";
}

/** The punctuation `text` starts with, which touches what precedes it. */
export function leadingPunctuation(text: string): string {
  return LEADING.exec(text.slice(0, 2 * MAX_GLUE))?.[0] ?? "";
}

const isText = (node: { t: string }): node is TextNode => node.t === "text" && typeof (node as { value?: unknown }).value === "string";

/**
 * `nodes` with each chip (`isChip`) that punctuation touches made a `glued` node holding it, the
 * punctuation taken off the texts beside it (a text left empty is dropped). A chip nothing touches
 * stays as it is, and so does a list without a chip: the same array, nothing copied.
 */
export function glueChips<N extends { t: string }, C extends N>(nodes: readonly N[], isChip: (node: N) => node is C): readonly (N | Glued<C>)[] {
  if (!nodes.some(isChip)) return nodes;
  const out: (N | Glued<C>)[] = [];
  /** The text after the last chip, less what that chip took from its start. */
  let rest: N | null = null;
  nodes.forEach((given, i) => {
    const node = rest ?? given;
    rest = null;
    if (!isChip(node)) {
      if (!isText(node) || node.value !== "") out.push(node);
      return;
    }
    const prev = out.at(-1);
    const before = prev !== undefined && isText(prev) ? trailingPunctuation(prev.value) : "";
    if (before !== "" && prev !== undefined && isText(prev)) {
      const kept = prev.value.slice(0, -before.length);
      if (kept === "") out.pop();
      else out[out.length - 1] = { ...prev, value: kept };
    }
    const next = nodes[i + 1];
    const after = next !== undefined && isText(next) ? leadingPunctuation(next.value) : "";
    if (after !== "" && next !== undefined && isText(next)) rest = { ...next, value: next.value.slice(after.length) };
    out.push(before === "" && after === "" ? node : { t: "glued", before, chip: node, after });
  });
  return out;
}

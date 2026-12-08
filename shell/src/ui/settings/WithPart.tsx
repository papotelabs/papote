// A translated sentence with elements drawn in it (a badge, a link, a fingerprint), each where its
// `{key}` placeholder is, so the words keep their order in any language (wiki: UI component
// guidelines › 1, "an element inside a sentence: a placeholder filled by `richText`"). The
// catalogues leave a placeholder they were given no value for as it is: a sentence is given here
// unfilled, cut at its elements' placeholders, and only then are its words filled (`values`), so a
// name holding `{link}` never becomes an element. Kept in Settings until `ui/lib` has it.

import { For, createMemo, type JSX } from "solid-js";
import { fill } from "../../state/catalog";

/** A piece of a sentence: its words, or the key of the element drawn there. */
export type Piece = { text: string } | { part: string };

/** `text` cut at the placeholders of `keys`; any other `{name}` stays as words. */
export function pieces(text: string, keys: readonly string[]): Piece[] {
  const out: Piece[] = [];
  let rest = 0;
  for (const m of text.matchAll(/\{(\w+)\}/g)) {
    const key = m[1] ?? "";
    if (!keys.includes(key)) continue;
    if (m.index > rest) out.push({ text: text.slice(rest, m.index) });
    out.push({ part: key });
    rest = m.index + m[0].length;
  }
  if (rest < text.length) out.push({ text: text.slice(rest) });
  return out;
}

/** `text` with each `{key}` of `parts` replaced by the element its function draws, its other placeholders filled from `values`. */
export function RichText(props: {
  text: string;
  parts: Readonly<Record<string, () => JSX.Element>>;
  values?: Readonly<Record<string, string | number>>;
}) {
  const cut = createMemo(() => pieces(props.text, Object.keys(props.parts)));
  return <For each={cut()}>{(p) => ("part" in p ? props.parts[p.part]?.() : <>{fill(p.text, { ...props.values })}</>)}</For>;
}

/** `text` with the element `part` drawn where its `{key}` is. */
export function WithPart(props: { text: string; key: string; part: JSX.Element }) {
  return <RichText text={props.text} parts={{ [props.key]: () => props.part }} />;
}

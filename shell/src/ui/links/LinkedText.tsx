// Text with the links of plugin schemes drawn as chips (LinkChip). A text that holds none is a
// plain text node, so the common case costs one `includes`. A chip is drawn with the punctuation
// written against it (state/chipGlue.ts, GluedChip.tsx).

import { For, Match, Switch, createMemo } from "solid-js";
import { glueChips } from "../../state/chipGlue";
import { splitLinks, type LinkSegment } from "../../state/linkText";
import { GluedChip } from "./GluedChip";
import { LinkChip, useLinkResolution } from "./LinkChip";

export { useLinkResolution };

type Link = Extract<LinkSegment, { t: "link" }>;
const isLink = (s: LinkSegment): s is Link => s.t === "link";
const chip = (l: Link) => <LinkChip link={l.link} label={l.label} />;

/** `resolve: false` when the caller asks the links itself (a message, for all its blocks at once). */
export function LinkedText(props: { text: string; resolve?: boolean }) {
  const segments = createMemo(() => splitLinks(props.text));
  const links = createMemo(() => {
    if (props.resolve === false) return [];
    const out: string[] = [];
    for (const s of segments()) if (s.t === "link") out.push(s.link);
    return out;
  });
  useLinkResolution(links);
  const drawn = createMemo(() => glueChips(segments(), isLink));
  return (
    <For each={drawn()}>
      {(s) => (
        <Switch>
          <Match when={s.t === "text" && s}>{(t) => t().value}</Match>
          <Match when={s.t === "link" && s}>{(l) => chip(l())}</Match>
          <Match when={s.t === "glued" && s}>{(g) => <GluedChip glued={g()}>{chip}</GluedChip>}</Match>
        </Switch>
      )}
    </For>
  );
}

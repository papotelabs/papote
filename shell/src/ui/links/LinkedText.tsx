// Text with the links of plugin schemes drawn as chips (LinkChip). A text that holds none is a
// plain text node, so the common case costs one `includes`.

import { For, Match, Switch, createMemo } from "solid-js";
import { splitLinks } from "../../state/linkText";
import { LinkChip, useLinkResolution } from "./LinkChip";

export { useLinkResolution };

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
  return (
    <For each={segments()}>
      {(s) => (
        <Switch>
          <Match when={s.t === "text" && s}>{(t) => t().value}</Match>
          <Match when={s.t === "link" && s}>{(l) => <LinkChip link={l().link} label={l().label} />}</Match>
        </Switch>
      )}
    </For>
  );
}

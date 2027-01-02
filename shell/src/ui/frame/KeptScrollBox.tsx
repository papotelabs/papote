// A frame's scrolling box that keeps its place (ui/lib/keptScroll.ts) under `keep`, per workspace:
// kept in the workspace's scope, so a deleted workspace's places go with it. Another workspace is
// another box, drawn anew, which restores that workspace's place.

import { Show, type JSX } from "solid-js";
import { useKeptScroll } from "../lib/keptScroll";
import { KeptScopeContext } from "../lib/useKept";

function Box(props: { keep: string; class: string; children: JSX.Element }) {
  const ref = useKeptScroll(() => props.keep);
  return <div ref={ref} class={props.class} data-kept-scroll={props.keep}>{props.children}</div>;
}

/** A `div` of class `class` whose scroll place is kept under `keep` for the workspace `workspace`. */
export function KeptScrollBox(props: { workspace: string; keep: string; class: string; children: JSX.Element }) {
  return (
    <Show when={props.workspace} keyed>
      {(slug) => (
        <KeptScopeContext.Provider value={() => ({ scope: "workspace", id: slug })}>
          <Box keep={props.keep} class={props.class}>{props.children}</Box>
        </KeptScopeContext.Provider>
      )}
    </Show>
  );
}

// The scroll of the shell's own box around a plugin view (a tab's page, a pane's body), kept in the
// view's scope (keptScope.ts) under a name of the host's (`host.…`, ui/lib/keptScroll.ts): a tab
// switch, a reload or a restart finds each page of a tab, and each pane, scrolled where it was left.
// A page of a tab is named by its place inside the tab (path and query), so each keeps its own; a
// place that names a secret conversation keeps nothing.

import { KEEP_NAME_MAX } from "@papote/plugin";
import type { JSX } from "solid-js";
import type { PluginQuery } from "../../state/pluginAddress";
import { placeNamesSecret } from "../../state/tabPlaces";
import { useKeptScroll, type KeptScrollRef } from "../lib/keptScroll";
import { KeptScopeContext } from "../lib/useKept";
import { viewKeptScope } from "./keptScope";

/** FNV-1a of `text`, as 8 hex digits: a short, stable stand-in for a place too long to be a name. */
export function shortHash(text: string): string {
  let h = 0x811c9dc5;
  for (let i = 0; i < text.length; i++) {
    h ^= text.charCodeAt(i);
    h = Math.imul(h, 0x01000193);
  }
  return (h >>> 0).toString(16).padStart(8, "0");
}

/**
 * The name a tab's page keeps its scroll under: `host.page:` and its place inside the tab, hashed
 * when too long for a `keep` name; undefined (nothing kept) when it names a secret conversation.
 */
export function pageScrollName(path: readonly string[], query: PluginQuery): string | undefined {
  if (placeNamesSecret(path, query)) return undefined;
  const keys = Object.keys(query).sort();
  const place = JSON.stringify([path, keys.map((k) => [k, query[k]])]);
  const name = `host.page:${place}`;
  return name.length <= KEEP_NAME_MAX ? name : `host.page#${shortHash(place)}`;
}

function Scroller(props: { name: () => string | undefined; children: (ref: KeptScrollRef) => JSX.Element }) {
  const ref = useKeptScroll(() => props.name());
  return <>{props.children(ref)}</>;
}

/**
 * Keeps the scroll of the box `children` gives the answered `ref` to, under `name`, in the scope
 * of the view `owner` names (`view`: `"<slot>:<id>"`), as the view's own `keep` elements are.
 */
export function KeptHostScroll(props: {
  owner: { workspace: string; plugin: string; view: string };
  name: () => string | undefined;
  children: (ref: KeptScrollRef) => JSX.Element;
}) {
  const scope = () => viewKeptScope(props.owner, null);
  return (
    <KeptScopeContext.Provider value={scope}>
      <Scroller name={props.name}>{props.children}</Scroller>
    </KeptScopeContext.Provider>
  );
}

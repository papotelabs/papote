// `keep`: an element keeps what the person set in it. The owner gives a component a name (a plugin
// view's shared `keep` prop, a shell screen's `keep`), and the component keeps under it what the
// person did to it and its owner never needs to know, then finds it again when drawn anew: after a
// tab switch, a reload, a restart. This is the manual for component authors.
//
// What a component keeps under `keep` (its own, the owner never reads it):
// - a size the person dragged (a splitter's share), a scroll position, a zoom and pan, a fold or an
//   expanded row the owner does not track.
// What stays the owner's (the view's logic must know it, so it goes through the owner's kept state,
// `keptState()` in a plugin view or state/kept.ts in the shell, or the address):
// - a field's text, a selection, a filter, a sort, the open sub-tab, anything sent as an event the
//   owner acts on.
//
// How:
//   const [share, setShare] = useKept(() => props.keep, "share", null, (v) => (typeof v === "number" ? v : undefined));
//   const [offsets, setOffsets] = useKept(() => props.keep, "scroll", null, readOffsets, { continuous: true });
// - `part` tells apart what one component keeps (`share`, `scroll`, `zoom`).
// - With no name (undefined, or one that is no `keep` name) it is a plain signal: nothing is stored.
// - It follows the name: an owner that gives another name (the same node now shows another item)
//   reads that item's value.
// - `continuous`: written 300 ms after the last change (a scroll, a zoom), else at once.
// - A value equal to `fallback` removes what is kept. `read` validates what storage holds.
// - Take `keep` as a prop of your own and never pass it down: a component below a kept element
//   must not inherit its name (two components would keep the same value).
//
// Scope: from `KeptScopeContext`. A plugin view provides `<workspace>/<plugin>/<view>` (a card in
// a conversation: `<conversation>/<plugin>/<view>`, so a secret conversation keeps nothing and a
// deleted one is pruned); see plugins/keptScope.ts. A shell screen may provide one too:
//   <KeptScopeContext.Provider value={() => ({ scope: "workspace", id: slug() })}>…
// With none, the name alone is kept on this machine (`papote.ui.element:<name>#<part>`), so a
// shell screen's name must be unique in the shell (`"activity.split"`).

import { isKeepName } from "@papote/plugin";
import { createContext, createMemo, createSignal, untrack, useContext, type Accessor } from "solid-js";
import { keptStore, type KeptRead, type KeptScope, type KeptStore } from "../../state/kept";

/** Where the kept elements below keep their values: a scope of state/kept.ts and the id within it. */
export interface KeptElementScope {
  scope: KeptScope;
  /** A workspace's slug or a conversation's id, then what tells its views apart: `dev/files/shell.tab:files`. */
  id: string;
}

export const KeptScopeContext = createContext<Accessor<KeptElementScope | null>>(() => null);

const anyValue = (value: unknown): unknown => value;
const STORES: Record<KeptScope, KeptStore<unknown>> = {
  window: keptStore("element", null, anyValue, { scope: "window", max: 2000 }),
  workspace: keptStore("element.ws", null, anyValue, { scope: "workspace", max: 5000 }),
  conversation: keptStore("element.conv", null, anyValue, { scope: "conversation", max: 2000 }),
};

/** Where `name`'s `part` is kept in `scope`; null when `name` is no `keep` name (nothing is kept). */
export function keptPlace(scope: KeptElementScope | null, name: unknown, part: string): { store: KeptStore<unknown>; id: string } | null {
  if (!isKeepName(name)) return null;
  const key = `${name}#${part}`;
  return scope === null ? { store: STORES.window, id: key } : { store: STORES[scope.scope], id: `${scope.id}/${key}` };
}

const jsonOf = (value: unknown): string | undefined => {
  try {
    return JSON.stringify(value);
  } catch {
    return undefined;
  }
};

/**
 * A component's own value kept under its owner's `keep` name (see this file's header): the
 * accessor and its setter. Call it in a component: the scope comes from the context.
 */
export function useKept<T>(
  keep: Accessor<unknown>,
  part: string,
  fallback: T,
  read: KeptRead<T>,
  options: { continuous?: boolean } = {},
): [Accessor<T>, (value: T) => void] {
  const scope = useContext(KeptScopeContext);
  const [local, setLocal] = createSignal<T>(fallback);
  const place = createMemo(() => keptPlace(scope(), keep(), part), null, {
    equals: (a, b) => a?.store === b?.store && a?.id === b?.id,
  });
  const fallbackJson = jsonOf(fallback);
  const get = (): T => {
    const at = place();
    if (at === null) return local();
    const stored = at.store.get(at.id);
    if (stored === null) return fallback;
    try {
      return read(stored) ?? fallback;
    } catch {
      return fallback;
    }
  };
  const set = (value: T): void => {
    const at = untrack(place);
    if (at === null) {
      setLocal(() => value);
      return;
    }
    if (jsonOf(value) === fallbackJson) at.store.forget(at.id);
    else at.store.set(at.id, value, { draft: options.continuous === true });
  };
  return [get, set];
}

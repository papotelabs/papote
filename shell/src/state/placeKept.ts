// A kept store by place (state/kept.ts): Home, or a workspace. A workspace's values live in a
// `workspace` store, pruned with the workspace; Home's in a `window` store of its own, as Home is
// no workspace. An entry may name more than its place (`more`: a form, a card): ids stay apart.

import { keptStore, type KeptRead } from "./kept";

/** One value per place (null: Home), and per `more` within it. */
export interface PlaceStore<T> {
  get(place: string | null, more?: string): T;
  set(place: string | null, value: T, more?: string): void;
  /** Back to the default, removed from storage at once. */
  forget(place: string | null, more?: string): void;
}

/** Home's id when nothing more is named. */
const HOME = "home";

/**
 * Declares, at module level, the workspace store `name` and Home's window store `<name>.home`.
 * Both names must be free (kept.ts's registry warns otherwise).
 */
export function keptPlaceStore<T>(name: string, fallback: T, read: KeptRead<T>, options: { draft?: boolean; max?: number } = {}): PlaceStore<T> {
  const inWorkspace = keptStore(name, fallback, read, { ...options, scope: "workspace" });
  const atHome = keptStore(`${name}.home`, fallback, read, { ...options, scope: "window", max: options.max ?? 20 });
  const at = (place: string | null, more: string | undefined) =>
    place === null
      ? { store: atHome, id: more ?? HOME }
      : { store: inWorkspace, id: more === undefined ? place : `${place}/${more}` };
  return {
    get: (place, more) => { const { store, id } = at(place, more); return store.get(id); },
    set: (place, value, more) => { const { store, id } = at(place, more); store.set(id, value); },
    forget: (place, more) => { const { store, id } = at(place, more); store.forget(id); },
  };
}

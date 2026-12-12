// Which tab of a `ui-tabs` strip the keys were pressed on, for its `key` event (RemoteTabs.tsx):
// focus moves among the tabs without selecting, so it is not always the `current` one.

/** The tab around `target` inside `strip` (its `data-key`), as `{ key }`; `{}` when focus is on no tab. */
export function focusedTabOf(strip: Pick<Element, "contains">, target: EventTarget | null): { key?: string } {
  const closest = (target as Partial<Pick<Element, "closest">> | null)?.closest;
  const found = typeof closest === "function" ? closest.call(target, "[data-key]") : null;
  const key = found !== null && strip.contains(found) ? (found as HTMLElement).dataset.key ?? null : null;
  return key === null ? {} : { key };
}

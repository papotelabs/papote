// Where focus goes after Ctrl+Shift+← → moved a tab (Tabs.tsx). The strip asks the caller to move
// the tab and draws it once the caller's order comes back; a caller whose tabs are rebuilt (a plugin
// view: its protocol has no "move", so the moved `ui-tab` is a new node) drops the focused button,
// and focus falls to the page. The strip keeps the moved key until the order changes, then focuses
// that tab again. No DOM here, so it is tested alone (test/tabMoveFocus.test.ts).

/** A keyboard move asked for and not drawn yet: the tab's key and the strip's order when asked. */
export interface PendingMove {
  key: string;
  order: string;
}

/** The order of `keys` as one string, to tell a change. */
export const orderOf = (keys: readonly string[]): string => JSON.stringify(keys);

/**
 * What a redraw of the strip with `keys` does with `pending`: `focus` the moved tab once the order
 * differs from the one the move was asked from and the tab is drawn; `wait` before (the same order,
 * or the tab not drawn, as between a removal and its insert). A tab closed meanwhile leaves the move
 * waiting until the next key or press on the strip forgets it.
 */
export function moveSettled(pending: PendingMove, keys: readonly string[]): "wait" | "focus" {
  return orderOf(keys) !== pending.order && keys.includes(pending.key) ? "focus" : "wait";
}

// Where the focus goes once a bell entry's x removed it (BellEntry.tsx), so it is never left on the
// page's body: the x of the entry taking its place (the next one folded under it), else of the next
// entry drawn, else of the one before; with none left, the list's Show older, else the dropdown's
// Close. The rows are drawn anew after a removal: entries are found again by their `data-entry`.

/** The entries drawn under `root`, in order. */
function rowsIn(root: ParentNode): HTMLElement[] {
  return [...root.querySelectorAll<HTMLElement>("[data-entry]")];
}

/** The entry the focus goes to once `id` leaves, decided while the rows are still drawn; `foldedNext` takes its place. */
export function neighbourOf(root: ParentNode, id: string, foldedNext: string | undefined): string | null {
  if (foldedNext !== undefined) return foldedNext;
  const ids = rowsIn(root).map((el) => el.dataset.entry);
  const at = ids.indexOf(id);
  if (at < 0) return null;
  return ids[at + 1] ?? ids[at - 1] ?? null;
}

/** Focuses the x of entry `id` as drawn now, else the dropdown's next way on. */
export function focusAfterRemoval(root: ParentNode, id: string | null): void {
  const row = id === null ? undefined : rowsIn(root).find((el) => el.dataset.entry === id);
  const target =
    row?.querySelector<HTMLElement>("[data-action='entry-dismiss']") ??
    root.querySelector<HTMLElement>("[data-action='bell-older']:not(:disabled)") ??
    root.querySelector<HTMLElement>("[data-action='bell-close']");
  target?.focus();
}

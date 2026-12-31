// Whether the page shows no modal `<dialog>` now: a host that opens a dialog by itself (not on a
// press) waits for this before it opens one over another. Watched only while `watching()` holds,
// so nothing observes the page the rest of the time.

import { createEffect, createSignal, onCleanup, type Accessor } from "solid-js";

const anyOpen = (): boolean => document.querySelector("dialog[open]") !== null;

export function createNoDialogOpen(watching: Accessor<boolean>): Accessor<boolean> {
  const [free, setFree] = createSignal(!anyOpen());
  createEffect(() => {
    if (!watching()) return;
    setFree(!anyOpen());
    // A dialog opens or closes by its `open` attribute; one may also be added or removed open.
    const observer = new MutationObserver(() => { setFree(!anyOpen()); });
    observer.observe(document.body, { subtree: true, childList: true, attributes: true, attributeFilter: ["open"] });
    onCleanup(() => { observer.disconnect(); });
  });
  return free;
}

// Between drawn tests of pages that keep their state (state/kept.ts) and their place in the
// address (ui/settings/keptPlace.ts): nothing of the last test's kept, the address back to its path.

import { resetKeptMemory } from "../src/state/keptCells";
import { navigate } from "../src/state/router";
import { resetHeldFields } from "../src/ui/settings/formDrafts";

/** Forgets every kept value, every form field held in memory and the address's query; call in `afterEach`, after unmounting. */
export function resetKept(): void {
  resetKeptMemory();
  resetHeldFields();
  localStorage.clear();
  navigate(window.location.pathname, { replace: true, exact: true });
}

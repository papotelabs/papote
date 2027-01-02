// Every shell test starts with no kept UI state (state/kept.ts): before each test, what the kept
// signals and stores hold in memory is dropped and their keys leave localStorage, this machine's
// (`papote.ui.…`) and each server's (`papote.@<host>/ui.…`). Every other `papote.*` key stays: tests
// that rely on one set it themselves. Run by vitest.config.ts (`setupFiles`).

import { beforeEach } from "vitest";
import { browserStorage, storedIds } from "../src/state/browserStorage";
import { resetKeptMemory } from "../src/state/keptCells";

/** A key of kept UI state: `papote.ui.…`, or a server's `papote.@<host>/ui.…`. */
export const KEPT_KEY = /^papote\.(?:@[^/]+\/)?ui\./;

/**
 * The storage a test sees: jsdom's, or one a test stubbed. Node's own (a getter in a node-environment
 * file) is left alone: reading it prints a warning, and nothing of the shell writes there.
 */
function testStorage(): Storage | null {
  const own = Object.getOwnPropertyDescriptor(globalThis, "localStorage");
  if (own !== undefined && "value" in own) return (own.value as Storage | undefined) ?? null;
  return typeof window === "undefined" ? null : browserStorage();
}

beforeEach(() => {
  resetKeptMemory();
  const store = testStorage();
  if (store === null) return;
  for (const key of storedIds("", store)) {
    if (!KEPT_KEY.test(key)) continue;
    try {
      store.removeItem(key);
    } catch {
      // A storage that refuses holds nothing a test could read back either.
    }
  }
});

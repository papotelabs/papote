// The worker's one view, made on first use by the toolkit's functions (index.ts, stateApi.ts).

import { createView } from "./view.js";
import type { View } from "./viewTypes.js";

let current: View | null = null;

/** The worker's view, made on first use: it listens to the shell from then on. */
export function workerView(): View {
  if (!current) {
    const scope = globalThis as { postMessage?: unknown; addEventListener?: unknown };
    if (typeof scope.postMessage !== "function" || typeof scope.addEventListener !== "function") {
      throw new TypeError("@papote/plugin/view runs in a Papote view's Web Worker");
    }
    current = createView(globalThis);
  }
  return current;
}

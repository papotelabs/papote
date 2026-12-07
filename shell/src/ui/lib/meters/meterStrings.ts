// The words of the meters and the status family: the shell's own, for what a view did not name.
// A per-area catalogue (ui-component-guidelines, rule 1), so a language is added in one place.

import type { StatusState } from "@papote/plugin";

/** A state's word when its `ui-status` or `ui-status-dot` has no `label`. */
export const STATE_WORD: Readonly<Record<StatusState, string>> = {
  idle: "Idle",
  pending: "Pending",
  running: "Running",
  stopping: "Stopping",
  succeeded: "Succeeded",
  failed: "Failed",
  stopped: "Stopped",
  warning: "Warning",
  error: "Error",
};

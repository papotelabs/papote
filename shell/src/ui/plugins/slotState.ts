// The `data-slot-state` of a lent slot: what it shows while the plugin tabs load and once they have.

export type SlotState = "hosted" | "failed" | "loading" | "empty";

/** `found`: the contribution is there; `tooHeavy`: what it is given is over the limit; `loading`: the plugins are not all in. */
export function slotState(found: boolean, tooHeavy: boolean, loading: boolean): SlotState {
  if (found) return tooHeavy ? "failed" : "hosted";
  return loading ? "loading" : "empty";
}

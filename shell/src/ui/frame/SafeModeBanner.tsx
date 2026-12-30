// A strip under the top bar while Papote runs in safe mode (state/safeMode.ts), saying why plugins'
// interface changes are missing and how to leave it. Nothing shows otherwise.

import { Show } from "solid-js";
import { SAFE_MODE_TEXT, safeMode } from "../../state/safeMode";
import { toastsBelow } from "./toastAnchor";

/** As the connection strip's, in the pending colours: something to know, not an error. */
const STRIP = "flex flex-none items-center gap-2 border-be px-4 py-[0.35rem] text-sm border-pending-border bg-pending-bg text-pending-text";

export function SafeModeBanner() {
  return (
    <Show when={safeMode()}>
      <output class={STRIP} data-safe-mode="" ref={toastsBelow}>
        {SAFE_MODE_TEXT}
      </output>
    </Show>
  );
}

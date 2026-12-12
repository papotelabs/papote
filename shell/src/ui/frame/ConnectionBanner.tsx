// A strip under the top bar while Papote's backend cannot be reached: the shell never just
// goes quiet. Nothing shows while connected. The words per status are in connectionText.ts.

import { Show } from "solid-js";
import { connection } from "../../state/client";
import { cx } from "../lib/native";
import { connectionBanner } from "./connectionText";

const STRIP = "flex flex-none items-center gap-2 border-be px-4 py-[0.35rem] text-sm";
/** Reconnecting: the pending colours. */
const WAITING = cx(STRIP, "border-pending-border bg-pending-bg text-pending-text");
/** Cannot reconnect: the error colours. */
const BAD = cx(STRIP, "border-bad-border bg-bad-bg text-bad-text");

export function ConnectionBanner() {
  const banner = () => connectionBanner(connection.status());
  return (
    <Show when={banner()}>
      {(b) => (
        <div class={b().bad ? BAD : WAITING} role={b().role} data-connection={b().kind}>
          {b().text}
        </div>
      )}
    </Show>
  );
}

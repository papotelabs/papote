// A strip under the top bar while Papote's backend cannot be reached: the shell never just
// goes quiet. Nothing shows while connected. The words per status are in connectionText.ts. A
// refused access key (the desktop app at a remote backend) carries a button that opens the Remote
// backend setting in a dialog: Settings itself needs the backend this strip says is out of reach.
// "Retry now" is disabled while the connection says it may not be used yet (it is limited, so a
// person pressing it cannot get their own address blocked by the server).

import { Show, createEffect, createSignal, onCleanup } from "solid-js";
import { cnt } from "../../api/connectionStrings";
import { connection } from "../../state/client";
import { rbt } from "../../state/remoteBackendStrings";
import { Button, Dialog } from "../lib";
import { cx } from "../lib/native";
import { RemoteBackend } from "../settings/RemoteBackend";
import { connectionBanner } from "./connectionText";
import { toastsBelow } from "./toastAnchor";

const STRIP = "flex flex-none items-center gap-2 border-be px-4 py-[0.35rem] text-sm";
/** Reconnecting: the pending colours. */
const WAITING = cx(STRIP, "border-pending-border bg-pending-bg text-pending-text");
/** Cannot reconnect: the error colours. */
const BAD = cx(STRIP, "border-bad-border bg-bad-bg text-bad-text");

export function ConnectionBanner() {
  // The clock only ticks while a wait runs, to count it down and to enable the button when it ends.
  const [now, setNow] = createSignal(Date.now());
  createEffect(() => {
    const until = connection.retryAt();
    setNow(Date.now());
    if (until <= Date.now()) return;
    const ticker = setInterval(() => {
      setNow(Date.now());
      if (Date.now() >= until) clearInterval(ticker);
    }, 500);
    onCleanup(() => { clearInterval(ticker); });
  });
  const banner = () => connectionBanner(connection.status(), now());
  const [fixing, setFixing] = createSignal(false);
  return (
    <Show when={banner()}>
      {(b) => (
        <>
          <div class={b().bad ? BAD : WAITING} role={b().role} data-connection={b().kind} ref={toastsBelow}>
            {b().text}
            <Show when={b().retry}>
              <Button data-action="retry-connection" disabled={now() < connection.retryAt()} onPress={() => { connection.retryNow(); }}>{cnt("key.retryNow")}</Button>
            </Show>
            <Show when={b().fix}>
              <Button data-action="open-remote-backend" onPress={() => { setFixing(true); }}>{cnt("key.change")}</Button>
            </Show>
          </div>
          <Show when={b().fix}>
            <Dialog open={fixing()} title={rbt("title")} onClose={() => { setFixing(false); }} data-dialog="remote-backend">
              <RemoteBackend always />
            </Dialog>
          </Show>
        </>
      )}
    </Show>
  );
}

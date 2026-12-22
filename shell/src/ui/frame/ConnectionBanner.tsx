// A strip under the top bar while Papote's backend cannot be reached: the shell never just
// goes quiet. Nothing shows while connected. The words per status are in connectionText.ts. A
// refused access key (the desktop app at a remote backend) carries a button that opens the Remote
// backend setting in a dialog: Settings itself needs the backend this strip says is out of reach.

import { Show, createSignal } from "solid-js";
import { cnt } from "../../api/connectionStrings";
import { connection } from "../../state/client";
import { rbt } from "../../state/remoteBackendStrings";
import { Button, Dialog } from "../lib";
import { cx } from "../lib/native";
import { RemoteBackend } from "../settings/RemoteBackend";
import { connectionBanner } from "./connectionText";

const STRIP = "flex flex-none items-center gap-2 border-be px-4 py-[0.35rem] text-sm";
/** Reconnecting: the pending colours. */
const WAITING = cx(STRIP, "border-pending-border bg-pending-bg text-pending-text");
/** Cannot reconnect: the error colours. */
const BAD = cx(STRIP, "border-bad-border bg-bad-bg text-bad-text");

export function ConnectionBanner() {
  const banner = () => connectionBanner(connection.status());
  const [fixing, setFixing] = createSignal(false);
  return (
    <Show when={banner()}>
      {(b) => (
        <>
          <div class={b().bad ? BAD : WAITING} role={b().role} data-connection={b().kind}>
            {b().text}
            <Show when={b().fix}>
              <Button data-action="retry-connection" onPress={() => { connection.retryNow(); }}>{cnt("key.retryNow")}</Button>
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

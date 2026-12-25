// Settings › Papote › General: Sign out and Sign out everywhere, drawn only in a browser tab holding
// a live session (state/browserAuth.ts `signedInBrowser`). Sign out ends this session on the backend;
// Sign out everywhere ends every session of it. Both forget the session here and load the page again,
// which shows the sign-in screen. The desktop app has nothing to sign out of.

import { Show, createSignal } from "solid-js";
import { signOutAndReload, signOutEverywhereAndReload, signedInBrowser } from "../../state/browserAuth";
import { sit } from "../../state/signInStrings";
import { Button, Heading, Text } from "../lib";
import { CARD } from "./look";

export function SignOut() {
  const [busy, setBusy] = createSignal(false);
  return (
    <Show when={signedInBrowser()}>
      <section class={CARD} data-settings-section="sign-out">
        <Heading level={3}>{sit("signOut")}</Heading>
        <Text emphasis="low">{sit("signOut.hint")}</Text>
        <div>
          <Button
            data-action="sign-out"
            disabled={busy()}
            onPress={() => {
              setBusy(true);
              void signOutAndReload();
            }}
          >
            {sit("signOut")}
          </Button>
        </div>
        <Text emphasis="low">{sit("signOutEverywhere.hint")}</Text>
        <div>
          <Button
            data-action="sign-out-everywhere"
            disabled={busy()}
            onPress={() => {
              setBusy(true);
              void signOutEverywhereAndReload();
            }}
          >
            {sit("signOutEverywhere")}
          </Button>
        </div>
      </section>
    </Show>
  );
}

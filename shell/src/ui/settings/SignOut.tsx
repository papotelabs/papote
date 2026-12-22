// Settings › Papote › General: Sign out, drawn only in a browser tab holding a live session
// (state/browserAuth.ts `signedInBrowser`). It ends the session on the backend, forgets it here and
// loads the page again, which shows the sign-in screen. The desktop app has nothing to sign out of.

import { Show, createSignal } from "solid-js";
import { signOutAndReload, signedInBrowser } from "../../state/browserAuth";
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
      </section>
    </Show>
  );
}

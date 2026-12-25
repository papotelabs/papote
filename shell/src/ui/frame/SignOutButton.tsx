// "Sign out" in the top bar, beside the Settings gear, in a browser tab holding a session only
// (state/browserAuth.ts `signedInBrowser`). Settings has it too, but not before a workspace exists.

import { Show, createSignal } from "solid-js";
import { signOutAndReload, signedInBrowser } from "../../state/browserAuth";
import { sit } from "../../state/signInStrings";
import { Button } from "../lib";

export function SignOutButton() {
  const [busy, setBusy] = createSignal(false);
  return (
    <Show when={signedInBrowser()}>
      <Button
        emphasis="low"
        data-action="sign-out-topbar"
        disabled={busy()}
        onPress={() => {
          setBusy(true);
          void signOutAndReload();
        }}
      >
        {sit("signOut")}
      </Button>
    </Show>
  );
}

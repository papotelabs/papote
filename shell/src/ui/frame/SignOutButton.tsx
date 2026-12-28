// "Sign out" in the top bar, beside the Settings gear, in a browser tab holding a session only
// (state/browserAuth.ts `signedInBrowser`). Settings has it too, but not before a workspace exists.
// Under 44rem it is an icon button, named and titled "Sign out", at the end of the bar's second row
// (Topbar.tsx), so the first row keeps room for the workspace's name.

import { Show, createSignal } from "solid-js";
import { signOutAndReload, signedInBrowser } from "../../state/browserAuth";
import { sit } from "../../state/signInStrings";
import { Button } from "../lib";
import { Icon } from "../lib/Icon";

/** Under 44rem: square, 44px, its words for assistive software only, the icon shown. */
const NARROW = "max-[44rem]:ms-auto max-[44rem]:inline-[44px] max-[44rem]:justify-center max-[44rem]:px-0!";

export function SignOutButton() {
  const [busy, setBusy] = createSignal(false);
  return (
    <Show when={signedInBrowser()}>
      <Button
        emphasis="low"
        class={NARROW}
        title={sit("signOut")}
        data-action="sign-out-topbar"
        disabled={busy()}
        onPress={() => {
          setBusy(true);
          void signOutAndReload();
        }}
      >
        <span aria-hidden="true" class="hidden max-[44rem]:contents"><Icon name="log-out" /></span>
        <span class="max-[44rem]:sr-only">{sit("signOut")}</span>
      </Button>
    </Show>
  );
}

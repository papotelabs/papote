// The one sign-in flow of Connected accounts for the app's life (state/accountConnect.ts), with its
// calls and words: a sign-in started on the page still ends right after the person leaves it. The
// topic `accounts` is held while one runs, to see it end.

import type { AccountsSnapshot } from "@bindings/AccountsSnapshot";
import { createEffect, createRoot } from "solid-js";
import { createConnectFlow } from "../../../state/accountConnect";
import { accountsErrorText, accountsRefusalOf } from "../../../state/accountRules";
import { cancelConnect, connectAccount } from "../../../state/accounts";
import { acx } from "../../../state/accountStrings";
import { messageOf, useTopic } from "../../../state/client";
import { noteDisabled } from "../../../state/experimental";
import { openInSystemBrowser } from "../../../state/external";
import { askUnlock } from "../../../state/unlockPrompt";

/** An `accounts.*` failure in words for `provider`'s group: a `-32008` turns the flag off, a locked store opens the unlock prompt. */
export function failureText(error: unknown, provider: string): string {
  noteDisabled(error);
  if (accountsRefusalOf(error) === "locked") askUnlock();
  return accountsErrorText(error, provider, messageOf);
}

export const connects = createConnectFlow({
  connect: connectAccount,
  cancel: cancelConnect,
  // A sign-in page: the system browser always, never the Browser tab, whose profile agents share.
  open: openInSystemBrowser,
  failed: (error, provider) => failureText(error, provider.name),
  words: { refused: acx("error.refused"), openFailed: acx("error.openFailed") },
});

createRoot(() => {
  const topic = useTopic<AccountsSnapshot>(() => (connects.anyRunning() ? "accounts" : null));
  createEffect(() => {
    const providers = topic().data?.providers;
    if (providers !== undefined) connects.observe(providers);
  });
});

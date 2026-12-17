// Sign out of an account (design: Connected accounts › 4.7, decision Q6): every plugin that uses it
// loses it, in every workspace, and Papote forgets its sign-in; "Also withdraw Papote's access at
// <provider>", ticked, asks the provider too. Once done its row is gone, so what it did (how many
// plugins lost it, and why the provider did not withdraw access) is said above the groups.

import type { AccountView } from "@bindings/AccountView";
import type { ProviderView } from "@bindings/ProviderView";
import { Show, createSignal } from "solid-js";
import { signOutAccount } from "../../../state/accounts";
import { acx, acxCount } from "../../../state/accountStrings";
import { listText } from "../../../state/catalog";
import { Button, Checkbox, Dialog, Glyph } from "../../lib";
import { workspaceName } from "./AccountRow";
import { failureText } from "./connect";

export function SignOutDialog(props: { open: boolean; account: AccountView; provider: ProviderView; onClose: () => void; onSaid: (text: string | null) => void }) {
  const [revoke, setRevoke] = createSignal(true);
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  const uses = () => props.account.usedBy.map((u) => acx("account.use", { plugin: u.plugin, workspace: workspaceName(u.workspace) }));
  const close = () => {
    if (busy()) return;
    setError(null);
    props.onClose();
  };
  const signOut = async () => {
    if (busy()) return;
    // Copies: the row's view goes with the account.
    const label = props.account.label;
    const provider = props.provider.name;
    setBusy(true);
    setError(null);
    try {
      const done = await signOutAccount(props.account.id, revoke());
      const lead = done.grantsRemoved > 0 ? acxCount("signOut.done", done.grantsRemoved, { account: label }) : acx("signOut.doneNone", { account: label });
      const notRevoked = revoke() && !done.revoked && done.words !== null ? ` ${acx("signOut.notRevoked", { provider, words: done.words })}` : "";
      props.onSaid(`${lead}${notRevoked}`);
      setBusy(false);
      props.onClose();
    } catch (err) {
      setError(failureText(err, provider));
      setBusy(false);
    }
  };
  return (
    <Dialog open={props.open} size="small" title={acx("signOut.title", { account: props.account.label })} onClose={close} data-dialog="account-sign-out">
      <ul class="m-0 flex flex-col gap-2 ps-5 text-sm">
        <li>
          <Show when={uses().length > 0} fallback={acx("signOut.grantsNone")}>
            {acx("signOut.grants")} {acx("signOut.usedBy", { uses: listText(uses()) })}
          </Show>
        </li>
        <li>{acx("signOut.tokens")}</li>
      </ul>
      <Checkbox
        checked={revoke()}
        label={acx("signOut.revoke", { provider: props.provider.name })}
        disabled={busy()}
        data-field="account-revoke"
        onChange={setRevoke}
      />
      <Show when={error()}>
        {(m) => <p class="m-0 text-xs text-bad-text" role="alert"><Glyph name="circle-alert" /> {m()}</p>}
      </Show>
      <div class="flex justify-end gap-2">
        <Button emphasis="low" disabled={busy()} data-action="account-sign-out-cancel" onPress={close}>{acx("signOut.cancel")}</Button>
        <Button tone="danger" disabled={busy()} aria-busy={busy()} data-action="account-sign-out-confirm" onPress={() => void signOut()}>
          {busy() ? acx("signOut.busy") : acx("signOut.confirm")}
        </Button>
      </div>
    </Dialog>
  );
}

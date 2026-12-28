// A provider's Advanced fold (design: Connected accounts › 7; mockup accounts/Connected accounts):
// the person's own OAuth client, which takes precedence over Papote's. The client id, and the
// client secret where the provider's token endpoint wants one, then Save, and Remove once one is
// set. Collapsed until opened. The secret is never shown back: its field is uncontrolled, read
// when Save is pressed and emptied at once; left empty, the saved one is kept. What a field takes
// is said in a hint under it, whole at any width.

import type { ProviderView } from "@bindings/ProviderView";
import { Show, createEffect, createSignal, on, untrack } from "solid-js";
import { clearClient, setClient } from "../../../state/accounts";
import { acx } from "../../../state/accountStrings";
import { Button, Glyph, TextField } from "../../lib";
import { Noted } from "../../lib/FieldNote";
import { FORM_ERROR } from "../../look";
import { ADV, ADV_BODY, ADV_SUMMARY, WS_ACTIONS } from "../look";
import { failureText } from "./connect";
import { AC_FIELDS } from "./look";

export function ClientForm(props: { provider: ProviderView }) {
  const id = () => props.provider.id;
  const [clientId, setClientId] = createSignal(untrack(() => props.provider.clientId ?? ""));
  // A client saved from another window shows here; what the person types meanwhile is replaced.
  createEffect(on(() => props.provider.clientId, (saved) => { setClientId(saved ?? ""); }, { defer: true }));
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  const [said, setSaid] = createSignal<string | null>(null);
  let secretEl: HTMLInputElement | undefined;
  const asksSecret = () => props.provider.needsClientSecret || props.provider.clientSecretSet;

  const run = async (action: () => Promise<unknown>, done: string) => {
    setBusy(true);
    setError(null);
    setSaid(null);
    try {
      await action();
      setSaid(done);
    } catch (err) {
      setError(failureText(err, props.provider.name));
    } finally {
      setBusy(false);
    }
  };
  const save = async () => {
    if (busy()) return;
    const typedId = clientId().trim();
    if (typedId === "") {
      setSaid(null);
      setError(acx("client.idEmpty"));
      return;
    }
    // Read once and emptied: the secret is kept in no signal.
    const typed = secretEl?.value ?? "";
    if (secretEl) secretEl.value = "";
    const provider = id();
    const secret = typed === "" ? null : typed;
    await run(() => setClient(provider, typedId, secret), acx("client.saved"));
  };
  const remove = async () => {
    if (busy()) return;
    if (secretEl) secretEl.value = "";
    const provider = id();
    await run(() => clearClient(provider), acx("client.removed"));
  };

  return (
    <details class={ADV} id={`accounts-${id()}-client`} data-part="own-client">
      <summary class={ADV_SUMMARY}>
        <h3 class="text-sm">{acx("client.summary")}</h3>
        <Show when={props.provider.ownClient}>
          <span class="text-xs text-muted">· {acx("client.set")}</span>
        </Show>
      </summary>
      <div class={ADV_BODY}>
        {/* What each field takes is a hint under it, not a placeholder: a placeholder is cut where the field is narrow, and gone once typed in. */}
        <div class={AC_FIELDS}>
          <Noted id={`accounts-${id()}-client-id-hint`} hint={acx("client.idHint")}>
            <TextField
              label={acx("client.id")}
              value={clientId()}
              disabled={busy()}
              autocomplete="off"
              spellcheck={false}
              aria-describedby={`accounts-${id()}-client-id-hint`}
              data-field="client-id"
              onInput={(v) => { setClientId(v); }}
              onSubmit={() => void save()}
            />
          </Noted>
          <Show when={asksSecret()}>
            <Noted id={`accounts-${id()}-client-secret-hint`} hint={acx(props.provider.clientSecretSet ? "client.secretSavedHint" : "client.secretHint")}>
              <TextField
                ref={(el) => { secretEl = el; }}
                type="password"
                label={acx("client.secret")}
                disabled={busy()}
                autocomplete="off"
                aria-describedby={`accounts-${id()}-client-secret-hint`}
                data-field="client-secret"
                onSubmit={() => void save()}
              />
            </Noted>
          </Show>
        </div>
        <div class={WS_ACTIONS}>
          <Button tone="primary" disabled={busy()} aria-busy={busy()} data-action="client-save" onPress={() => void save()}>
            {busy() ? acx("client.saving") : acx("client.save")}
          </Button>
          <Show when={props.provider.ownClient}>
            <Button
              emphasis="low"
              disabled={busy()}
              aria-label={acx("client.removeLabel", { provider: props.provider.name })}
              data-action="client-remove"
              onPress={() => void remove()}
            >
              {acx("client.remove")}
            </Button>
          </Show>
          <output class="text-xs text-muted">{said() ?? ""}</output>
        </div>
        <Show when={error()}>
          {(m) => <p class={`${FORM_ERROR} m-0`} role="alert" data-part="client-error"><Glyph name="circle-alert" /> {m()}</p>}
        </Show>
      </div>
    </details>
  );
}

// The unlock prompt (mockups generic/settings-secrets.html and core-cards.html, #secx-unlock): what
// needs a secret, the master password, Not now and Unlock. One for the app, opened by
// `askUnlock` (state/unlockPrompt.ts). The password is read from the field when Unlock is pressed
// and the field emptied at once: it is never in a signal, a store or a log. Unlock lasts until
// Papote quits or the person locks it; there is no auto-lock.

import { Show, createSignal, createUniqueId } from "solid-js";
import { messageOf } from "../../state/client";
import { followLink, settingsHref } from "../../state/router";
import { secretsErrorText, secretsRefusalOf } from "../../state/secretRules";
import { unlockStore } from "../../state/secrets";
import { secx } from "../../state/secretStrings";
import { closeUnlock, unlockRequest } from "../../state/unlockPrompt";
import { Button, Dialog, Glyph, TextField } from "../lib";
import { TOOL_LINK } from "../dock/look";
import { InvestigateError } from "../InvestigateButton";
import { SX_DIALOG_ACTS, SX_ERR, SX_FIELD_WIDE, SX_WHO } from "./look";

export function UnlockPrompt() {
  const [busy, setBusy] = createSignal(false);
  const [wrong, setWrong] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  const fieldId = createUniqueId();
  let field: HTMLInputElement | undefined;

  const reset = () => {
    if (field) field.value = "";
    setWrong(false);
    setError(null);
  };
  const close = () => {
    reset();
    closeUnlock();
  };

  const submit = async () => {
    if (busy() || !field) return;
    const password = field.value;
    field.value = "";
    setWrong(false);
    setError(null);
    if (password === "") {
      setError(secx("check.empty"));
      field.focus();
      return;
    }
    setBusy(true);
    try {
      await unlockStore(password);
      close();
    } catch (err) {
      if (secretsRefusalOf(err) === "wrongPassword") setWrong(true);
      else setError(secretsErrorText(err, messageOf));
      field.focus();
    } finally {
      setBusy(false);
    }
  };

  const secretsHref = () => settingsHref("security/secrets");

  return (
    <Dialog open={unlockRequest() !== null} title={secx("unlock.title")} size="small" data-dialog="unlock-secrets" onClose={close}>
      <Show when={unlockRequest()?.plugin ?? unlockRequest()?.secret}>
        <div class={SX_WHO} data-unlock-who="">
          <Glyph name="key" />
          <span>
            <Show when={unlockRequest()?.plugin} fallback={<span class="font-mono">{unlockRequest()?.secret}</span>}>
              {(plugin) => (
                <>
                  <b>{plugin()}</b>{" "}
                  {secx("unlock.needs")}{" "}
                  <span class="font-mono">{unlockRequest()?.secret ?? ""}</span>
                </>
              )}
            </Show>
            <Show when={unlockRequest()?.workspace}>
              {(ws) => <span class="text-muted"> {secx("unlock.where", { workspace: ws() })}</span>}
            </Show>
          </span>
        </div>
      </Show>
      <label class={SX_FIELD_WIDE} for={fieldId}>
        {secx("unlock.password")}
        <TextField
          ref={field}
          id={fieldId}
          type="password"
          autocomplete="current-password"
          // The modal dialog focuses it when it opens: the person came here to type it.
          autofocus
          placeholder={secx("unlock.placeholder")}
          aria-invalid={wrong() || error() !== null ? "true" : undefined}
          aria-describedby={`${fieldId}-said`}
          data-field="master-password"
          onSubmit={() => void submit()}
        />
      </label>
      <div id={`${fieldId}-said`} role="alert">
        <Show when={wrong()}>
          <span class={SX_ERR}>{secx("unlock.wrong")}</span> <span class="text-xs text-muted">{secx("unlock.wrongMore")}</span>
        </Show>
        <Show when={error()}>{(m) => <span class={SX_ERR}>{m()}</span>}</Show>
      </div>
      {/* Not for the empty field: that is the person's to fix. */}
      <Show when={error() === secx("check.empty") ? null : error()}>
        {(m) => <InvestigateError surface="settings" area="Unlock prompt" message={m()} plugin={unlockRequest()?.plugin ?? undefined} />}
      </Show>
      <p class="m-0 text-xs text-muted">
        {secx("unlock.noteStart")}
        <a class={TOOL_LINK} href={secretsHref()} data-link="settings-secrets" onClick={(e) => { close(); followLink(e, secretsHref()); }}>
          {secx("unlock.settings")}
        </a>
        {secx("unlock.noteEnd")}
      </p>
      <div class={SX_DIALOG_ACTS}>
        <Button emphasis="low" size="large" data-action="unlock-not-now" onPress={close}>{secx("unlock.notNow")}</Button>
        <Button tone="primary" size="large" disabled={busy()} data-action="unlock-store" onPress={() => void submit()}>
          {busy() ? secx("unlock.busy") : secx("unlock.submit")}
        </Button>
      </div>
    </Dialog>
  );
}

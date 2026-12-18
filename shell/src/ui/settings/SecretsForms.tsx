// Settings › Secrets' password forms (mockup generic/settings-secrets.html): set a master password
// (typed twice), change it (the current one first), and move the key back into the OS vault (the
// password to confirm). Passwords are read from the fields when the button is pressed and the
// fields emptied at once: never in a signal, a store or a log.

import { Show, createSignal, createUniqueId, type JSX } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { messageOf } from "../../state/client";
import { MIN_PASSWORD, newPasswordProblem, secretsErrorText } from "../../state/secretRules";
import { moveKeyToVault, setMasterPassword } from "../../state/secrets";
import { secx } from "../../state/secretStrings";
import { Button, Dialog, TextField } from "../lib";
import { SX_DIALOG_ACTS, SX_ERR, SX_FIELD_WIDE, SX_PWSET } from "../secrets/look";

/** A labelled password field whose value stays in the DOM until read. */
function PasswordField(props: { label: string; ref: (el: HTMLInputElement) => void; autocomplete: string; name: string; describedBy?: string; onSubmit?: () => void }) {
  const id = createUniqueId();
  return (
    <label class={SX_FIELD_WIDE} for={id}>
      {props.label}
      <TextField
        ref={props.ref}
        id={id}
        type="password"
        autocomplete={props.autocomplete}
        data-field={props.name}
        aria-describedby={props.describedBy}
        onSubmit={() => props.onSubmit?.()}
      />
    </label>
  );
}

/** Reads and empties fields. */
function take(...fields: (HTMLInputElement | undefined)[]): string[] {
  return fields.map((f) => {
    const v = f?.value ?? "";
    if (f) f.value = "";
    return v;
  });
}

/**
 * Sets the first master password, or switches from the vault to one: two fields, the rule under
 * them, the button. `onDone` after the store answered.
 */
export function NewPasswordForm(props: { submitLabel: string; note?: string; onCancel?: () => void; onDone: () => void }) {
  let first: HTMLInputElement | undefined;
  let again: HTMLInputElement | undefined;
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  const hintId = createUniqueId();
  const submit = async () => {
    if (busy()) return;
    const [password, repeat] = take(first, again);
    const problem = newPasswordProblem(password ?? "", repeat ?? "");
    if (problem !== null) {
      setError(problem);
      first?.focus();
      return;
    }
    setError(null);
    setBusy(true);
    try {
      await setMasterPassword(password ?? "", null);
      props.onDone();
    } catch (err) {
      setError(secretsErrorText(err, messageOf));
    } finally {
      setBusy(false);
    }
  };
  return (
    <div class={SX_PWSET} data-form="new-master-password">
      <PasswordField label={secx("key.newPassword")} ref={(el) => { first = el; }} autocomplete="new-password" name="first-password" describedBy={hintId} />
      <PasswordField label={secx("key.again")} ref={(el) => { again = el; }} autocomplete="new-password" name="first-password-again" describedBy={hintId} onSubmit={() => void submit()} />
      <p class="secx-wide text-xs text-muted" id={hintId}>{secx("key.hint", { min: MIN_PASSWORD })}</p>
      <Show when={error()}>{(m) => <><p class={`secx-wide ${SX_ERR}`} role="alert">{m()}</p><InvestigateError class="secx-wide inline-flex flex-wrap items-center gap-2" surface="settings" area="Secrets" message={m()} /></>}</Show>
      <div class="secx-wide flex flex-wrap items-center gap-2">
        <Button tone="primary" disabled={busy()} data-action="use-master-password" onPress={() => void submit()}>{props.submitLabel}</Button>
        <Show when={props.onCancel}>{(cancel) => <Button emphasis="low" data-action="cancel-master-password" onPress={() => { take(first, again); cancel()(); }}>{secx("key.cancel")}</Button>}</Show>
        <Show when={props.note}>{(n) => <span class="text-xs text-muted">{n()}</span>}</Show>
      </div>
    </div>
  );
}

/** A dialog's buttons and its error line. */
function DialogFoot(props: { error: string | null; busy: boolean; submit: string; action: string; onCancel: () => void; onSubmit: () => void }): JSX.Element {
  return (
    <>
      <Show when={props.error}>{(m) => <><p class={`m-0 ${SX_ERR}`} role="alert">{m()}</p><InvestigateError surface="settings" area="Secrets" message={m()} /></>}</Show>
      <div class={SX_DIALOG_ACTS}>
        <Button emphasis="low" size="large" onPress={() => { props.onCancel(); }}>{secx("key.cancel")}</Button>
        <Button tone="primary" size="large" disabled={props.busy} data-action={props.action} onPress={() => { props.onSubmit(); }}>{props.submit}</Button>
      </div>
    </>
  );
}

/** Change the master password: the current one, then the new one twice. */
export function ChangePasswordDialog(props: { open: boolean; onClose: () => void }) {
  let current: HTMLInputElement | undefined;
  let first: HTMLInputElement | undefined;
  let again: HTMLInputElement | undefined;
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  const close = () => {
    take(current, first, again);
    setError(null);
    props.onClose();
  };
  const submit = async () => {
    if (busy()) return;
    const [now, password, repeat] = take(current, first, again);
    if ((now ?? "") === "") {
      setError(secx("check.empty"));
      current?.focus();
      return;
    }
    const problem = newPasswordProblem(password ?? "", repeat ?? "");
    if (problem !== null) {
      setError(problem);
      first?.focus();
      return;
    }
    setBusy(true);
    try {
      await setMasterPassword(password ?? "", now ?? "");
      close();
    } catch (err) {
      setError(secretsErrorText(err, messageOf));
    } finally {
      setBusy(false);
    }
  };
  return (
    <Dialog open={props.open} title={secx("change.title")} size="small" data-dialog="change-master-password" onClose={close}>
      <PasswordField label={secx("change.current")} ref={(el) => { current = el; }} autocomplete="current-password" name="current-password" />
      <PasswordField label={secx("change.new")} ref={(el) => { first = el; }} autocomplete="new-password" name="new-password" />
      <PasswordField label={secx("change.again")} ref={(el) => { again = el; }} autocomplete="new-password" name="new-password-again" onSubmit={() => void submit()} />
      <p class="m-0 text-xs text-muted">{secx("change.hint", { min: MIN_PASSWORD })}</p>
      <DialogFoot error={error()} busy={busy()} submit={secx("change.submit")} action="submit-change-password" onCancel={close} onSubmit={() => void submit()} />
    </Dialog>
  );
}

/** Back to the OS vault: the password proves it is the person (needed while the store is locked). */
export function ToVaultDialog(props: { open: boolean; locked: boolean; onClose: () => void }) {
  let field: HTMLInputElement | undefined;
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  const close = () => {
    take(field);
    setError(null);
    props.onClose();
  };
  const submit = async () => {
    if (busy()) return;
    const [password] = take(field);
    if (props.locked && (password ?? "") === "") {
      setError(secx("check.empty"));
      field?.focus();
      return;
    }
    setBusy(true);
    try {
      await moveKeyToVault(password === undefined || password === "" ? null : password);
      close();
    } catch (err) {
      setError(secretsErrorText(err, messageOf));
    } finally {
      setBusy(false);
    }
  };
  return (
    <Dialog open={props.open} title={secx("toVault.title")} size="small" data-dialog="switch-to-vault" onClose={close}>
      <p class="m-0 text-sm">{secx("toVault.lede")}</p>
      <PasswordField label={secx("toVault.password")} ref={(el) => { field = el; }} autocomplete="current-password" name="vault-password" onSubmit={() => void submit()} />
      <DialogFoot error={error()} busy={busy()} submit={secx("toVault.submit")} action="submit-switch-to-vault" onCancel={close} onSubmit={() => void submit()} />
    </Dialog>
  );
}

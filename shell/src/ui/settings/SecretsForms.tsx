// Settings › Secrets' password forms (mockup generic/settings-secrets.html): set a master password
// (typed twice), change it (the current one first), and move the key back into the OS vault (the
// password to confirm). Passwords are read from the fields when the button is pressed and the
// fields emptied once sent: never in a signal, a store or a log.
//
// A typing mistake (an empty or short password, two entries that differ, a wrong current password)
// is said right under the field it is about, which is marked invalid, described by the sentence
// and focused; only that field is emptied, the others keep what was typed, in the fields alone.
// A real failure (the store's file cannot be read, no vault…) is said above the buttons, with
// Investigate.

import { Show, createSignal, createUniqueId, type JSX } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { messageOf } from "../../state/client";
import { MIN_PASSWORD, newPasswordMistake, refusedPasswordMistake, secretsErrorText, type PasswordField, type PasswordMistake } from "../../state/secretRules";
import { moveKeyToVault, setMasterPassword } from "../../state/secrets";
import { secx } from "../../state/secretStrings";
import { Button, Dialog, TextField } from "../lib";
import { SX_DIALOG_ACTS, SX_ERR, SX_FIELD_WIDE, SX_PWSET } from "../secrets/look";

/** A labelled password field whose value stays in the DOM until read, and the mistake made in it underneath. */
function PasswordInput(props: {
  label: string;
  ref: (el: HTMLInputElement) => void;
  autocomplete: string;
  name: string;
  describedBy?: string;
  /** The typing mistake this field is about, in words. */
  mistake: string | null;
  /** A request runs: nothing typed meanwhile, which a late refusal would empty. */
  busy: boolean;
  /** The person types in it again: its mistake was about another text. */
  onEdit: () => void;
  onSubmit?: () => void;
}) {
  const id = createUniqueId();
  const described = () => [props.mistake === null ? null : `${id}-mistake`, props.describedBy ?? null].filter((s) => s !== null).join(" ");
  return (
    <div class="flex min-inline-0 flex-col gap-1">
      <label class={SX_FIELD_WIDE} for={id}>
        {props.label}
        <TextField
          ref={props.ref}
          id={id}
          type="password"
          autocomplete={props.autocomplete}
          data-field={props.name}
          disabled={props.busy}
          aria-invalid={props.mistake === null ? undefined : "true"}
          aria-describedby={described() === "" ? undefined : described()}
          onInput={() => { props.onEdit(); }}
          onSubmit={() => props.onSubmit?.()}
        />
      </label>
      <Show when={props.mistake}>
        {(m) => <p id={`${id}-mistake`} class={`m-0 ${SX_ERR}`} role="alert" data-field-error={props.name}>{m()}</p>}
      </Show>
    </div>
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

type Fields = Partial<Record<PasswordField, HTMLInputElement | undefined>>;

/**
 * What a password form says went wrong: a typing mistake at its field, or a real failure above the
 * buttons. `fields` are the form's own; the new password's two entries go together.
 */
function createTrouble(fields: () => Fields) {
  const [mistake, setMistake] = createSignal<PasswordMistake | null>(null);
  const [failure, setFailure] = createSignal<string | null>(null);
  /** Says a mistake under its field, emptied (with the second entry when it is the first) and focused. */
  const show = (found: PasswordMistake) => {
    const all = fields();
    take(all[found.field], ...(found.field === "first" ? [all.again] : []));
    setFailure(null);
    setMistake(found);
    all[found.field]?.focus();
  };
  return {
    failure,
    /** The mistake to say under `field`; null when it has none. */
    at: (field: PasswordField) => (mistake()?.field === field ? (mistake()?.text ?? null) : null),
    clear: () => { setMistake(null); setFailure(null); },
    edited: () => setMistake(null),
    show,
    /** A refused call: a wrong or too short password is a mistake at its field when the form has it; the rest is a failure. */
    refused: (err: unknown) => {
      const found = refusedPasswordMistake(err);
      if (found !== null && fields()[found.field] !== undefined) {
        show(found);
        return;
      }
      setMistake(null);
      setFailure(secretsErrorText(err, messageOf));
    },
  };
}

/** A real failure, with Investigate: never drawn for a typing mistake. */
function Failure(props: { message: string | null; class?: string }): JSX.Element {
  return (
    <Show when={props.message}>
      {(m) => (
        <>
          <p class={`m-0 ${props.class ?? ""} ${SX_ERR}`} role="alert" data-form-error="">{m()}</p>
          <InvestigateError class={`${props.class ?? ""} inline-flex flex-wrap items-center gap-2`} surface="settings" area="Secrets" message={m()} />
        </>
      )}
    </Show>
  );
}

/**
 * Sets the first master password, or switches from the vault to one: two fields, the rule under
 * them, the button. `onDone` after the store answered.
 */
export function NewPasswordForm(props: { submitLabel: string; note?: string; onCancel?: () => void; onDone: () => void }) {
  let first: HTMLInputElement | undefined;
  let again: HTMLInputElement | undefined;
  const [busy, setBusy] = createSignal(false);
  const trouble = createTrouble(() => ({ first, again }));
  const hintId = createUniqueId();
  const submit = async () => {
    if (busy()) return;
    const found = newPasswordMistake(first?.value ?? "", again?.value ?? "");
    if (found !== null) {
      trouble.show(found);
      return;
    }
    const [password] = take(first, again);
    trouble.clear();
    setBusy(true);
    try {
      await setMasterPassword(password ?? "", null);
      props.onDone();
    } catch (err) {
      // Before the refusal is said: its field takes the focus, which a disabled one cannot.
      setBusy(false);
      trouble.refused(err);
    } finally {
      setBusy(false);
    }
  };
  return (
    <div class={SX_PWSET} data-form="new-master-password">
      <PasswordInput label={secx("key.newPassword")} ref={(el) => { first = el; }} autocomplete="new-password" name="first-password" describedBy={hintId} busy={busy()} mistake={trouble.at("first")} onEdit={trouble.edited} />
      <PasswordInput label={secx("key.again")} ref={(el) => { again = el; }} autocomplete="new-password" name="first-password-again" describedBy={hintId} busy={busy()} mistake={trouble.at("again")} onEdit={trouble.edited} onSubmit={() => void submit()} />
      <p class="sx-wide text-xs text-muted" id={hintId}>{secx("key.hint", { min: MIN_PASSWORD })}</p>
      <Failure message={trouble.failure()} class="sx-wide" />
      <div class="sx-wide flex flex-wrap items-center gap-2">
        <Button tone="primary" disabled={busy()} data-action="use-master-password" onPress={() => void submit()}>{props.submitLabel}</Button>
        <Show when={props.onCancel}>{(cancel) => <Button emphasis="low" data-action="cancel-master-password" onPress={() => { take(first, again); cancel()(); }}>{secx("key.cancel")}</Button>}</Show>
        <Show when={props.note}>{(n) => <span class="text-xs text-muted">{n()}</span>}</Show>
      </div>
    </div>
  );
}

/** A dialog's failure line and its buttons. */
function DialogFoot(props: { failure: string | null; busy: boolean; submit: string; action: string; onCancel: () => void; onSubmit: () => void }): JSX.Element {
  return (
    <>
      <Failure message={props.failure} />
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
  const trouble = createTrouble(() => ({ current, first, again }));
  const close = () => {
    take(current, first, again);
    trouble.clear();
    props.onClose();
  };
  const submit = async () => {
    if (busy()) return;
    const found: PasswordMistake | null = (current?.value ?? "") === ""
      ? { field: "current", text: secx("check.empty") }
      : newPasswordMistake(first?.value ?? "", again?.value ?? "");
    if (found !== null) {
      trouble.show(found);
      return;
    }
    const [now, password] = take(current, first, again);
    trouble.clear();
    setBusy(true);
    try {
      await setMasterPassword(password ?? "", now ?? "");
      close();
    } catch (err) {
      setBusy(false);
      trouble.refused(err);
    } finally {
      setBusy(false);
    }
  };
  return (
    <Dialog open={props.open} title={secx("change.title")} size="small" data-dialog="change-master-password" onClose={close}>
      <PasswordInput label={secx("change.current")} ref={(el) => { current = el; }} autocomplete="current-password" name="current-password" busy={busy()} mistake={trouble.at("current")} onEdit={trouble.edited} />
      <PasswordInput label={secx("change.new")} ref={(el) => { first = el; }} autocomplete="new-password" name="new-password" busy={busy()} mistake={trouble.at("first")} onEdit={trouble.edited} />
      <PasswordInput label={secx("change.again")} ref={(el) => { again = el; }} autocomplete="new-password" name="new-password-again" busy={busy()} mistake={trouble.at("again")} onEdit={trouble.edited} onSubmit={() => void submit()} />
      <p class="m-0 text-xs text-muted">{secx("change.hint", { min: MIN_PASSWORD })}</p>
      <DialogFoot failure={trouble.failure()} busy={busy()} submit={secx("change.submit")} action="submit-change-password" onCancel={close} onSubmit={() => void submit()} />
    </Dialog>
  );
}

/** Back to the OS vault: the password proves it is the person (needed while the store is locked). */
export function ToVaultDialog(props: { open: boolean; locked: boolean; onClose: () => void }) {
  let field: HTMLInputElement | undefined;
  const [busy, setBusy] = createSignal(false);
  const trouble = createTrouble(() => ({ current: field }));
  const close = () => {
    take(field);
    trouble.clear();
    props.onClose();
  };
  const submit = async () => {
    if (busy()) return;
    if (props.locked && (field?.value ?? "") === "") {
      trouble.show({ field: "current", text: secx("check.empty") });
      return;
    }
    const [password] = take(field);
    trouble.clear();
    setBusy(true);
    try {
      await moveKeyToVault(password === undefined || password === "" ? null : password);
      close();
    } catch (err) {
      setBusy(false);
      trouble.refused(err);
    } finally {
      setBusy(false);
    }
  };
  return (
    <Dialog open={props.open} title={secx("toVault.title")} size="small" data-dialog="switch-to-vault" onClose={close}>
      <p class="m-0 text-sm">{secx("toVault.lede")}</p>
      <PasswordInput label={secx("toVault.password")} ref={(el) => { field = el; }} autocomplete="current-password" name="vault-password" busy={busy()} mistake={trouble.at("current")} onEdit={trouble.edited} onSubmit={() => void submit()} />
      <DialogFoot failure={trouble.failure()} busy={busy()} submit={secx("toVault.submit")} action="submit-switch-to-vault" onCancel={close} onSubmit={() => void submit()} />
    </Dialog>
  );
}

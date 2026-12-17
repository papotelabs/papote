// An API provider's key on its row of Settings › Providers & models (Anthropic, OpenAI): where the
// key comes from (its environment variable, which wins, or a key saved in Papote), never the key;
// with a locked secret store, the advice to unlock it and Unlock… (the list is read again once
// unlocked, as the server detects again then); else a password field with Save key, and Remove
// saved key while one is saved (`providers.setKey`). The value is read from the field when Save is
// pressed and the field emptied at once: it is never in a signal, a store or a log. The words are
// in state/providerStrings.ts (`key.`), the readings in state/providers.ts.

import type { ProviderKeyStatus } from "@bindings/ProviderKeyStatus";
import { Show, createEffect, createSignal, on } from "solid-js";
import { pt } from "../../state/providerStrings";
import { keyErrorLine, keySourceLine, offersKeyField, type KeyError, type ProvidersBusy } from "../../state/providers";
import { askUnlock } from "../../state/unlockPrompt";
import { Button, Glyph, TextField } from "../lib";
import { PV_KEY, PV_KEY_ADVICE, PV_KEY_ERROR, PV_KEY_FORM, PV_LINE } from "./look";

export function ProviderKey(props: {
  /** The row's provider id (`openai`) and name (`OpenAI API`). */
  provider: string;
  label: string;
  keyStatus: ProviderKeyStatus;
  /** The row's problem is `key-locked`: the store may hold its key and cannot be read. */
  locked: boolean;
  busy: ProvidersBusy | null;
  /** This row's failed save or removal. */
  error: KeyError | null;
  /** This row's key was just saved or removed (`remove`). */
  done: { remove: boolean } | null;
  onSetKey: (provider: string, key: string | null) => Promise<boolean>;
  /** After the store was unlocked from this row: the page lists the providers again. */
  onUnlocked: () => void;
}) {
  let field: HTMLInputElement | undefined;
  /** "Paste a key first", said before anything is sent; gone once any action starts or ends. */
  const [empty, setEmpty] = createSignal(false);
  createEffect(on(() => props.busy, () => { setEmpty(false); }, { defer: true }));
  const id = () => `provider-key-${props.provider}`;
  const mine = () => (props.busy?.kind === "key" && props.busy.provider === props.provider ? props.busy : null);
  const message = () => (empty() ? pt("key.empty") : props.error === null ? null : keyErrorLine(props.error));
  /** The field's value is refused: empty, or the server would not save it. */
  const invalid = () => empty() || props.error?.remove === false;

  const save = () => {
    if (props.busy !== null || !field) return;
    const value = field.value.trim();
    field.value = "";
    if (value === "") {
      setEmpty(true);
      field.focus();
      return;
    }
    setEmpty(false);
    void props.onSetKey(props.provider, value);
  };
  const remove = () => {
    if (props.busy !== null) return;
    setEmpty(false);
    void props.onSetKey(props.provider, null);
  };

  return (
    <div class={PV_KEY} data-pv="key" data-key-source={props.keyStatus.variableSet ? "variable" : props.keyStatus.saved === true ? "saved" : props.keyStatus.saved === null ? "unknown" : "none"}>
      <p class={PV_LINE} id={`${id()}-source`} data-pv="key-source">{keySourceLine(props.keyStatus)}</p>
      <Show when={props.locked}>
        <p class={PV_KEY_ADVICE} data-pv="key-locked">
          <Glyph name="lock" />
          <span>{pt("key.locked")}</span>
          <Button data-key-action="unlock" onPress={() => { askUnlock({ onUnlocked: props.onUnlocked }); }}>{pt("key.unlock")}</Button>
        </p>
      </Show>
      <Show when={offersKeyField(props.keyStatus)}>
        <div class={PV_KEY_FORM}>
          <TextField
            ref={field}
            type="password"
            // Not a site password: no browser or password manager should offer to fill or keep it.
            autocomplete="new-password"
            data-1p-ignore
            data-lpignore="true"
            spellcheck={false}
            label={pt("key.label", { provider: props.label })}
            labelHidden
            placeholder={props.keyStatus.saved === true ? pt("key.placeholderReplace") : pt("key.placeholder")}
            aria-describedby={message() === null ? `${id()}-hint` : `${id()}-hint ${id()}-error`}
            aria-invalid={invalid() ? true : undefined}
            data-key-field={props.provider}
            onKeyDown={(e) => {
              // Enter saves this key alone.
              if (e.key === "Enter" && !e.isComposing) {
                e.preventDefault();
                save();
              }
            }}
          />
          <Button
            tone="primary"
            disabled={props.busy !== null}
            aria-busy={mine()?.remove === false}
            aria-label={pt("key.saveLabel", { provider: props.label })}
            data-key-action="save"
            onPress={save}
          >
            {mine()?.remove === false ? pt("key.saving") : pt("key.save")}
          </Button>
          <Show when={props.keyStatus.saved === true}>
            <Button
              tone="danger"
              emphasis="low"
              disabled={props.busy !== null}
              aria-busy={mine()?.remove === true}
              aria-label={pt("key.removeLabel", { provider: props.label })}
              data-key-action="remove"
              onPress={remove}
            >
              {mine()?.remove === true ? pt("key.removing") : pt("key.remove")}
            </Button>
          </Show>
        </div>
        <p class="m-0 text-xs text-muted" id={`${id()}-hint`}>{pt("key.hint", { variable: props.keyStatus.variable })}</p>
      </Show>
      <Show when={message()}>
        {(m) => <p class={PV_KEY_ERROR} id={`${id()}-error`} role="alert" data-pv="key-error"><Glyph name="circle-alert" /> {m()}</p>}
      </Show>
      <output class="block m-0 text-xs text-muted empty:hidden" data-pv="key-done">
        {props.done === null ? "" : pt(props.done.remove ? "key.removed" : "key.saved")}
      </output>
    </div>
  );
}

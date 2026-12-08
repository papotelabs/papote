// A plugin setting of type `secret` (mockup generic/plugin-settings.html, #sec-set…#sec-edit;
// wiki: Secrets › As built): whether it is set, never its value. Set… or Replace… opens a masked
// field that goes straight into the store (`secrets.set`) and empties on Save; Clear clears it;
// a locked store offers Unlock…. Whether it is set follows the topic `secrets`. The value is read
// from the field when Save is pressed and kept nowhere.

import { Match, Show, Switch, createResource, createSignal, createUniqueId } from "solid-js";
import { messageOf } from "../../state/client";
import { followLink, settingsHref } from "../../state/router";
import { secretsErrorText, secretsRefusalOf } from "../../state/secretRules";
import { clearSecret, listSecrets, setSecret, useSecrets } from "../../state/secrets";
import { settingAnchor } from "../../state/settingsAnchor";
import { secx } from "../../state/secretStrings";
import { askUnlock } from "../../state/unlockPrompt";
import { Badge, Button, Glyph, TextField } from "../lib";
import { contextMenu } from "../lib/contextMenu";
import { TOOL_LINK } from "../dock/look";
import { NMAIN, NMETA } from "../look";
import { SX_DOTS, SX_EDIT, SX_SECROW, SX_SECSET } from "../secrets/look";
import { secretSettingEntries } from "./settingsMenus";
import { RichText } from "./WithPart";

export interface SecretSettingProps {
  plugin: string;
  pluginName: string;
  /** The setting's key, which is the secret's id. */
  setting: string;
  title: string;
  description: string | undefined;
  workspaceName: string;
}

/** The row's state word, for `data-secret-state`: a locked store hides whether it is set. */
function secretState(locked: boolean, isSet: boolean): "locked" | "set" | "unset" {
  if (locked) return "locked";
  return isSet ? "set" : "unset";
}

export function SecretSetting(props: SecretSettingProps) {
  const topic = useSecrets();
  // Is it declared? (`secrets.set` refuses a secret the manifest does not declare.)
  const [declared] = createResource(() => props.plugin, (p) => listSecrets(p));
  const known = () => (declared.state === "ready" ? declared().secrets.some((s) => s.id === props.setting) : null);
  const status = () => topic().data?.status;
  const locked = () => status()?.locked ?? false;
  const isSet = () => topic().data?.set[props.plugin]?.includes(props.setting) ?? false;
  const reference = () => `secret:${props.plugin}/${props.setting}`;
  const [editing, setEditing] = createSignal(false);
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  const [said, setSaid] = createSignal<string | null>(null);
  const id = createUniqueId();
  let field: HTMLInputElement | undefined;

  const unlock = () => { askUnlock({ plugin: props.pluginName, secret: reference(), workspace: props.workspaceName }); };
  const fail = (err: unknown) => {
    if (secretsRefusalOf(err) === "locked") unlock();
    setError(secretsErrorText(err, messageOf));
  };
  const open = () => {
    setSaid(null);
    setError(null);
    setEditing(true);
    queueMicrotask(() => field?.focus());
  };
  const cancel = () => {
    if (field) field.value = "";
    setError(null);
    setEditing(false);
  };
  const save = async () => {
    if (busy() || !field) return;
    const value = field.value;
    field.value = "";
    if (value === "") {
      setError(secx("setting.empty"));
      field.focus();
      return;
    }
    setBusy(true);
    setError(null);
    try {
      await setSecret(props.plugin, props.setting, value);
      setEditing(false);
      setSaid(secx("setting.saved"));
    } catch (err) {
      fail(err);
    } finally {
      setBusy(false);
    }
  };
  const clear = async () => {
    if (busy()) return;
    setBusy(true);
    setError(null);
    setSaid(null);
    try {
      await clearSecret(props.plugin, props.setting);
      setSaid(secx("setting.cleared"));
    } catch (err) {
      fail(err);
    } finally {
      setBusy(false);
    }
  };
  const secretsHref = () => settingsHref("secrets");
  const menu = () => secretSettingEntries(
    { reference: reference(), locked: locked(), isSet: isSet(), busy: busy(), known: known(), editing: editing() },
    { unlock, open, clear: () => void clear() },
  );

  return (
    <div class={SX_SECROW} data-setting={props.setting} data-anchor={settingAnchor(props.setting)} data-secret-setting={reference()} data-secret-state={secretState(locked(), isSet())} ref={(el) => { contextMenu(el, menu); }}>
      <div class={NMAIN}>
        <b id={`${id}-label`}>{props.title}</b>
        <span class={NMETA} id={`${id}-hint`}>
          <Show when={props.description}>{(d) => <>{d()} </>}</Show>
          <RichText
            text={secx("setting.where")}
            values={{ plugin: props.pluginName }}
            parts={{
              store: () => <a class={TOOL_LINK} href={secretsHref()} onClick={(e) => { followLink(e, secretsHref()); }}>{secx("setting.store")}</a>,
              reference: () => <span class="font-mono">{reference()}</span>,
            }}
          />
        </span>
        <Show when={known() === false}>
          <span class="text-xs text-bad-text">{secx("setting.undeclared", { plugin: props.pluginName })}</span>
        </Show>
      </div>
      <div class={SX_SECSET}>
        <Switch>
          <Match when={topic().status === "loading"}>
            <output class="text-xs text-muted">{secx("setting.loading")}</output>
          </Match>
          <Match when={locked()}>
            <Badge tone="warning" icon="lock">{secx("setting.locked")}</Badge>
            <Button data-action="unlock-secret" onPress={unlock}>{secx("setting.unlock")}</Button>
          </Match>
          <Match when={isSet()}>
            <Badge tone="success">{secx("setting.set")}</Badge>
            <span class={SX_DOTS} aria-hidden="true">●●●●●●●●</span>
            <span class="sr-only">{secx("setting.hidden")}</span>
            <Button disabled={busy() || known() === false} data-action="replace-secret" aria-describedby={`${id}-label`} onPress={open}>{secx("setting.replace")}</Button>
            <Button tone="danger" disabled={busy()} data-action="clear-secret" aria-describedby={`${id}-label`} onPress={() => void clear()}>{secx("setting.clear")}</Button>
          </Match>
          <Match when={true}>
            <Badge>{secx("setting.unset")}</Badge>
            <Show when={!editing()}>
              <Button tone="primary" disabled={busy() || known() === false} data-action="set-secret" aria-describedby={`${id}-label`} onPress={open}>{secx("setting.setButton")}</Button>
            </Show>
          </Match>
        </Switch>
      </div>
      <Show when={editing() && !locked()}>
        <div class={SX_EDIT} data-secret-edit="">
          <TextField
            ref={field}
            type="password"
            autocomplete="off"
            spellcheck={false}
            placeholder={secx("setting.placeholder")}
            aria-labelledby={`${id}-label`}
            aria-describedby={`${id}-note`}
            data-field="secret-value"
            onKeyDown={(e) => {
              // Enter saves this value alone: the settings form around it is not submitted.
              if (e.key === "Enter" && !e.isComposing) {
                e.preventDefault();
                void save();
              }
            }}
          />
          <Button tone="primary" disabled={busy()} data-action="save-secret" onPress={() => void save()}>{secx("setting.save")}</Button>
          <Button emphasis="low" data-action="cancel-secret" onPress={cancel}>{secx("setting.cancel")}</Button>
          <p class="text-xs text-muted" id={`${id}-note`}>{secx("setting.editNote")}</p>
        </div>
      </Show>
      <Show when={error()}>
        {(m) => (
          <p class="col-span-full m-0 text-xs text-bad-text" role="alert">
            <Glyph name="circle-alert" /> {m()}
          </p>
        )}
      </Show>
      <output class="block col-span-full m-0 text-xs text-muted empty:hidden">{said() ?? ""}</output>
    </div>
  );
}

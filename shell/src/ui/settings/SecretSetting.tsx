// A plugin setting of type `secret` (mockup generic/plugin-settings.html, #sec-set…#sec-edit;
// wiki: Secrets › The shell): whether it is set, never its value until the person asks. Set… or
// Replace… opens a masked field that goes straight into the store (`secrets.set`, never
// `plugin.settings.set`) and empties on Save; Clear clears it (`secrets.clear`); Show reads it
// back (`secrets.revealSetting`) into the page for 30 s at most, as the `secret` card's Show does
// (ui/secrets/revealWindow.ts); a locked store offers Unlock…. Whether it is set follows the topic
// `secrets`. The value is read from the field when Save is pressed, or written into one element on
// Show, and kept nowhere else.

import { Match, Show, Switch, createEffect, createResource, createSignal, createUniqueId, on } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { messageOf } from "../../state/client";
import { followLink, settingsHref } from "../../state/router";
import { secretsErrorText, secretsRefusalOf } from "../../state/secretRules";
import { clearSecret, listSecrets, revealSetting, setSecret, useSecrets } from "../../state/secrets";
import { settingAnchor } from "../../state/settingsAnchor";
import { secx } from "../../state/secretStrings";
import { askUnlock } from "../../state/unlockPrompt";
import { Badge, Button, Glyph, TextField } from "../lib";
import { cx } from "../lib/native";
import { contextMenu } from "../lib/contextMenu";
import { TOOL_LINK } from "../dock/look";
import { NMAIN, NMETA } from "../look";
import { SX_DOTS, SX_EDIT, SX_LEFT, SX_SECROW, SX_SECSET, SX_SHOWN } from "../secrets/look";
import { createRevealWindow } from "../secrets/revealWindow";
import { InlineMarkdown } from "./InlineMarkdown";
import { secretSettingEntries } from "./settingsMenus";
import { RichText } from "./WithPart";

export interface SecretSettingProps {
  /** The workspace's slug, whose settings page it is (`secrets.revealSetting`). */
  workspace: string;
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
  // Show's window: hidden after 30 s, on Hide, on leaving the page and when Papote loses focus.
  const reveal = createRevealWindow();
  // Hidden too when the value can no longer be the one shown: the store locked or the secret
  // cleared (from another window too), or the row now names another secret.
  createEffect(on(() => locked() || !isSet(), (gone) => { if (gone) reveal.hide(); }));
  createEffect(on([() => props.workspace, () => props.plugin, () => props.setting], () => { reveal.hide(); }, { defer: true }));

  const unlock = () => { askUnlock({ plugin: props.pluginName, secret: reference(), workspace: props.workspaceName }); };
  const fail = (err: unknown) => {
    if (secretsRefusalOf(err) === "locked") unlock();
    setError(secretsErrorText(err, messageOf));
  };
  const open = () => {
    reveal.hide();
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
    reveal.hide();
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
  const show = async () => {
    if (busy()) return;
    setBusy(true);
    setError(null);
    setSaid(null);
    try {
      reveal.show(await revealSetting(props.workspace, props.plugin, props.setting));
    } catch (err) {
      const reason = secretsRefusalOf(err);
      if (reason === "locked") fail(err);
      else if (reason === "unavailable") setError(secx("setting.unavailable", { plugin: props.pluginName }));
      else setError(secx("setting.showFailed", { message: secretsErrorText(err, messageOf) }));
    } finally {
      setBusy(false);
    }
  };
  const secretsHref = () => settingsHref("security/secrets");
  const menu = () => secretSettingEntries(
    { reference: reference(), locked: locked(), isSet: isSet(), busy: busy(), known: known(), editing: editing(), shown: reveal.shown() },
    { unlock, open, clear: () => void clear(), show: () => void show(), hide: reveal.hide },
  );

  return (
    <div class={SX_SECROW} data-setting={props.setting} data-anchor={settingAnchor(props.setting)} data-secret-setting={reference()} data-secret-state={secretState(locked(), isSet())} data-secret-shown={reveal.shown() ? "" : undefined} ref={(el) => { contextMenu(el, menu); }}>
      <div class={NMAIN}>
        <b id={`${id}-label`}>{props.title}</b>
        <span class={NMETA} id={`${id}-hint`}>
          <Show when={props.description}>{(d) => <><InlineMarkdown text={d()} />{" "}</>}</Show>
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
            <Show
              when={reveal.shown()}
              fallback={
                <>
                  <span class={SX_DOTS} aria-hidden="true">●●●●●●●●</span>
                  <span class="sr-only">{secx("setting.hidden")}</span>
                  <Button icon="eye" disabled={busy() || known() === false} data-action="show-secret" aria-describedby={`${id}-label`} onPress={() => void show()}>{secx("setting.show")}</Button>
                </>
              }
            >
              <Button icon="eye-off" data-action="hide-secret" aria-describedby={`${id}-label`} onPress={reveal.hide}>{secx("setting.hide")}</Button>
            </Show>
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
      {/* The value is written into this span on Show and wiped on hide; it is never in a signal. */}
      <fieldset
        class={cx(SX_SHOWN, "col-span-full m-0 min-inline-0")}
        hidden={!reveal.shown()}
        aria-label={secx("setting.shownLabel", { setting: props.title })}
        data-secret-value=""
        data-no-selection-copy=""
        onCopy={(e) => { e.preventDefault(); }}
      >
        <span ref={reveal.target} class="min-inline-0 [overflow-wrap:anywhere]" />
        <span class={SX_LEFT} aria-live="off">{secx("setting.hidesIn", { seconds: reveal.left() })}</span>
      </fieldset>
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
            <InvestigateError class="ms-2 inline-flex flex-wrap items-center gap-2" surface="settings" area="Plugin settings: secret" message={m()} plugin={props.plugin} details={{ Setting: props.setting }} />
          </p>
        )}
      </Show>
      <output class="block col-span-full m-0 text-xs text-muted empty:hidden">{said() ?? ""}</output>
    </div>
  );
}

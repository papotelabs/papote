// Settings › This workspace › Plugins that sit idle (mockup generic/settings-workspace.html,
// #idle-stop; wiki: Plugin runtime › As built: the idle stop): "Stop idle plugins after N
// minutes", or Never (0), saved with `settings.set` as the per-turn cap is (the field shows the
// snapshot until the person types); then the workspace's plugins and the state of each process,
// a failed one with Reload. The "keeps running" badge is not drawn: the PluginView does not say
// `backend.keepAlive` (a request for the Rust side).

import type { Workspace } from "@bindings/Workspace";
import { For, Match, Show, Switch, createEffect, createSignal, on } from "solid-js";
import { messageOf, setSettings } from "../../state/client";
import { pl } from "../../state/pluginLifeStrings";
import { pluginList, usePlugins } from "../../state/plugins";
import { followLink, pluginSettingsHref } from "../../state/router";
import { DEFAULT_IDLE_MINUTES, IDLE_MINUTES_RANGE, saveIdle } from "../../state/settingsForm";
import { Button, ButtonLink, Checkbox, TextField } from "../lib";
import { LOADING_LINE, NMAIN, NMETA } from "../look";
import { SX_PLIST, SX_PROW } from "../secrets/look";
import { CARD, SETROW_STACK, WS_ACTIONS, WS_FIELD, WS_FIELD_ERROR, WS_UNIT } from "./look";
import { ProcessLine } from "./ProcessLine";

export function IdleStop(props: { workspace: Workspace }) {
  const saved = () => props.workspace.settings;
  const [minutes, setMinutes] = createSignal<string | null>(null);
  const [never, setNever] = createSignal<boolean | null>(null);
  const [error, setError] = createSignal<string | null>(null);
  const [saveError, setSaveError] = createSignal<string | null>(null);
  const [saving, setSaving] = createSignal(false);
  const [done, setDone] = createSignal<string | null>(null);

  // Another workspace in `?ws=`: what was typed for the previous one must not be saved to this one.
  createEffect(on(() => props.workspace.slug, () => {
    setMinutes(null);
    setNever(null);
    setError(null);
    setSaveError(null);
    setDone(null);
  }, { defer: true }));

  const isNever = () => never() ?? saved().pluginIdleMinutes === 0;
  const fieldText = () => minutes() ?? String(saved().pluginIdleMinutes === 0 ? DEFAULT_IDLE_MINUTES : saved().pluginIdleMinutes);
  const edited = () => {
    setDone(null);
    setSaveError(null);
  };

  const save = async (event: SubmitEvent) => {
    event.preventDefault();
    if (saving()) return;
    edited();
    setSaving(true);
    const slug = props.workspace.slug;
    const outcome = await saveIdle(slug, { minutes: minutes(), never: never() }, saved(), setSettings);
    setSaving(false);
    if (props.workspace.slug !== slug) return;
    switch (outcome.kind) {
      case "invalid":
        setError(outcome.errors.minutes);
        return;
      case "failed":
        setError(null);
        setSaveError(messageOf(outcome.error));
        return;
      case "unchanged":
      case "saved":
        setError(null);
        setMinutes(null);
        setNever(null);
        setDone(outcome.kind === "saved" ? pl("idle.saved") : pl("idle.unchanged"));
    }
  };

  return (
    <form class={CARD} id="idle-stop" aria-labelledby="idle-h" novalidate onSubmit={(e) => void save(e)}>
      <div>
        <h2 id="idle-h">{pl("idle.h")}</h2>
        <p class="text-xs text-muted">{pl("idle.lede")}</p>
      </div>
      <div>
        <div class={SETROW_STACK}>
          <div class={NMAIN}>
            <b id="idle-label">{pl("idle.field")}</b>
            <span class={NMETA} id="idle-hint">{pl("idle.hint", { minutes: DEFAULT_IDLE_MINUTES, max: IDLE_MINUTES_RANGE.max })}</span>
          </div>
          <div class={WS_FIELD}>
            <div class="flex flex-wrap items-center gap-3">
              <label class={WS_UNIT} classList={{ "opacity-60": isNever() }}>
                <TextField
                  class="font-mono"
                  type="number"
                  inputmode="numeric"
                  min={IDLE_MINUTES_RANGE.min}
                  max={IDLE_MINUTES_RANGE.max}
                  step="1"
                  name="pluginIdleMinutes"
                  data-setting="pluginIdleMinutes"
                  aria-label={pl("idle.fieldLabel")}
                  aria-describedby={error() ? "idle-hint idle-error" : "idle-hint"}
                  aria-invalid={error() ? "true" : undefined}
                  disabled={isNever()}
                  value={fieldText()}
                  onInput={(v) => { setMinutes(v); setError(null); edited(); }}
                />{" "}
                {pl("idle.unit")}
              </label>
              <Checkbox
                label={pl("idle.never")}
                aria-label={pl("idle.neverLabel")}
                checked={isNever()}
                data-setting="pluginIdleNever"
                onChange={(on) => { setNever(on); setError(null); edited(); }}
              />
            </div>
            <Show when={error()}>{(m) => <p class={WS_FIELD_ERROR} id="idle-error">{m()}</p>}</Show>
          </div>
        </div>
      </div>
      <div class={WS_ACTIONS}>
        <Button type="submit" tone="primary" size="large" disabled={saving()} data-action="save-idle-stop">
          {saving() ? pl("idle.saving") : pl("idle.save")}
        </Button>
        <Show when={saveError()}>{(m) => <p class="text-xs text-bad-text" role="alert" data-save-error="">{pl("idle.failed", { message: m() })}</p>}</Show>
        <output class="block text-xs text-muted">{done() ?? ""}</output>
      </div>
      <PluginStates workspace={props.workspace} />
    </form>
  );
}

/** The workspace's added plugins and their processes now. */
function PluginStates(props: { workspace: Workspace }) {
  const plugins = usePlugins(() => props.workspace.slug);
  const added = () => pluginList(plugins().data).filter((p) => p.added !== null);
  return (
    <div class="flex flex-col gap-2">
      <h3>{pl("idle.listH", { workspace: props.workspace.name })}</h3>
      <Switch>
        <Match when={plugins().status === "error"}>
          <p class="m-0 text-xs text-bad-text" role="alert">{pl("idle.listFailed", { message: plugins().error ?? "" })}</p>
        </Match>
        <Match when={plugins().status === "loading"}>
          <output class={LOADING_LINE}>{pl("idle.listLoading")}</output>
        </Match>
        <Match when={added().length === 0}>
          <p class="m-0 text-sm text-muted">{pl("idle.listEmpty", { workspace: props.workspace.name })}</p>
        </Match>
        <Match when={true}>
          <ul class={SX_PLIST} aria-label={pl("idle.listLabel", { workspace: props.workspace.name })} data-plugin-states="">
            <For each={added()}>
              {(p) => (
                <li class={SX_PROW} data-plugin-row={p.id}>
                  <b>{p.name}</b>
                  <ProcessLine plugin={p} workspace={props.workspace.slug} idleMinutes={props.workspace.settings.pluginIdleMinutes} />
                  <Show when={p.settings !== null} fallback={<span />}>
                    <ButtonLink
                      emphasis="low"
                      href={pluginSettingsHref(p.id, props.workspace.slug)}
                      aria-label={pl("state.settingsLabel", { plugin: p.name })}
                      onPress={(e) => { followLink(e, pluginSettingsHref(p.id, props.workspace.slug)); }}
                    >
                      {pl("state.settings")}
                    </ButtonLink>
                  </Show>
                </li>
              )}
            </For>
          </ul>
        </Match>
      </Switch>
    </div>
  );
}

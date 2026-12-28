// Settings › This workspace › Plugins that sit idle (mockup generic/settings-workspace.html,
// #idle-stop; wiki: Plugin runtime › As built: the idle stop): "Stop idle plugins after N
// minutes", or Never (0), saved with `settings.set` as the per-turn cap is (the field shows the
// snapshot until the person types); then the workspace's plugins and the state of each process,
// a failed one with Reload. The "keeps running" badge is not drawn: the PluginView does not say
// `backend.keepAlive` (a request for the Rust side).

import type { Workspace } from "@bindings/Workspace";
import { For, Match, Show, Switch, createSignal } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { pl, plCount } from "../../state/pluginLifeStrings";
import { pluginList, usePlugins } from "../../state/plugins";
import { followLink, pluginSettingsHref } from "../../state/router";
import { DEFAULT_IDLE_MINUTES, IDLE_MINUTES_RANGE, saveIdle, type IdleDraft } from "../../state/settingsForm";
import { ButtonLink, Checkbox, TextField } from "../lib";
import { Disclosure } from "../lib/feedback/Feedback";
import { LOADING_LINE, NMAIN, NMETA } from "../look";
import { LimitsActions, createLimitsForm } from "./LimitsForm";
import { CARD, PROC_LIST, PROC_ROW, SETROW_STACK, WS_FIELD, WS_ROW_ERROR, WS_UNIT } from "./look";
import { ProcessLine } from "./ProcessLine";

export function IdleStop(props: { workspace: Workspace }) {
  const saved = () => props.workspace.settings;
  const form = createLimitsForm<IdleDraft, { minutes: string | null }>({
    slug: () => props.workspace.slug,
    blank: () => ({ drafts: { minutes: null, never: null }, errors: { minutes: null } }),
    save: (slug, draft, request) => saveIdle(slug, draft, saved(), request),
    doneText: (outcome) => (outcome === "saved" ? pl("idle.saved") : pl("idle.unchanged")),
  });
  const error = () => form.errors().minutes;
  /** A change of the field or of Never: its error goes with it. */
  const edit = (next: Partial<IdleDraft>) => {
    form.setDrafts({ ...form.drafts(), ...next });
    form.setErrors({ minutes: null });
  };

  const isNever = () => form.drafts().never ?? saved().pluginIdleMinutes === 0;
  const fieldText = () => form.drafts().minutes ?? String(saved().pluginIdleMinutes === 0 ? DEFAULT_IDLE_MINUTES : saved().pluginIdleMinutes);
  const failed = () => {
    const m = form.saveError();
    return m === null ? null : pl("idle.failed", { message: m });
  };

  return (
    <form class={CARD} id="idle-stop" aria-labelledby="idle-h" novalidate onSubmit={(e) => void form.submit(e)}>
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
                  onInput={(v) => { edit({ minutes: v }); }}
                />{" "}
                {pl("idle.unit")}
              </label>
              <Checkbox
                label={pl("idle.never")}
                aria-label={pl("idle.neverLabel")}
                checked={isNever()}
                data-setting="pluginIdleNever"
                onChange={(on) => { edit({ never: on }); }}
              />
            </div>
          </div>
          <Show when={error()}>{(m) => <p class={WS_ROW_ERROR} id="idle-error">{m()}</p>}</Show>
        </div>
      </div>
      <LimitsActions
        action="save-idle-stop"
        saving={form.saving()}
        save={pl("idle.save")}
        savingText={pl("idle.saving")}
        failed={failed()}
        done={form.done()}
      />
      <PluginStates workspace={props.workspace} />
    </form>
  );
}

/** The workspace's added plugins and their processes now, folded until opened: the list can be long. */
function PluginStates(props: { workspace: Workspace }) {
  const plugins = usePlugins(() => props.workspace.slug);
  const added = () => pluginList(plugins().data).filter((p) => p.added !== null);
  const [open, setOpen] = createSignal(false);
  return (
    <Disclosure
      label={pl("idle.listH", { workspace: props.workspace.name })}
      detail={plugins().status === "ready" ? plCount("idle.listCount", added().length) : undefined}
      open={open()}
      onToggle={setOpen}
    >
      <Switch>
        <Match when={plugins().status === "error"}>
          <p class="m-0 text-xs text-bad-text" role="alert">{pl("idle.listFailed", { message: plugins().error ?? "" })}</p>
          <InvestigateError surface="settings" area="Idle stop" message={pl("idle.listFailed", { message: plugins().error ?? "" })} details={{ Workspace: props.workspace.name }} />
        </Match>
        <Match when={plugins().status === "loading"}>
          <output class={LOADING_LINE}>{pl("idle.listLoading")}</output>
        </Match>
        <Match when={added().length === 0}>
          <p class="m-0 text-sm text-muted">{pl("idle.listEmpty", { workspace: props.workspace.name })}</p>
        </Match>
        <Match when={true}>
          <ul class={PROC_LIST} aria-label={pl("idle.listLabel", { workspace: props.workspace.name })} data-plugin-states="">
            <For each={added()}>
              {(p) => (
                <li class={PROC_ROW} data-plugin-row={p.id}>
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
    </Disclosure>
  );
}

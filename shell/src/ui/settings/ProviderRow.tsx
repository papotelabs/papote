// One provider of Settings › Providers & models: its dot, name, kind and status; why it is not
// configured, in a sentence of ours (the server's detail is its tooltip, or a second line where it
// tells more: a version and path, a refusal); what to do; its models; the default mark and why.
// At its end, one action: Make default on an available row, else what fixes its problem, a link to
// where its API key is set, Unlock (the secret store hides the key) or Detect again. The words are in state/providerStrings.ts, the
// readings in state/providers.ts.

import type { ProviderState } from "@bindings/ProviderState";
import type { ProviderStatus } from "@bindings/ProviderStatus";
import type { ProvidersView } from "@bindings/ProvidersView";
import type { Tone } from "@papote/plugin";
import { Match, Show, Switch } from "solid-js";
import { providerDot } from "../../state/pame";
import { pt } from "../../state/providerStrings";
import { adviceLine, detailLine, kindLabel, modelsText, offersMakeDefault, problemLine, reasonLine, rowFix, stateLabel, type AddedPlugins, type ProvidersBusy } from "../../state/providers";
import { followLink, pluginSettingsHref, storeHref } from "../../state/router";
import { askUnlock } from "../../state/unlockPrompt";
import { provDot } from "../dock/look";
import { Badge, Button, ButtonLink } from "../lib";
import { contextMenu } from "../lib/contextMenu";
import { cx } from "../lib/native";
import { NMAIN } from "../look";
import { providerEntries } from "./settingsMenus";
import { BADGE_NON, PV_DETAIL, PV_DOT_PLACE, PV_LINE, PV_NAME, PV_PROBLEM, PV_ROW, PV_ROW_DEFAULT } from "./look";

const STATE_TONE: Record<ProviderState, Tone> = { available: "success", "not-configured": "warning", "not-supported-yet": "neutral" };

export function ProviderRow(props: {
  row: ProviderStatus;
  view: ProvidersView;
  busy: ProvidersBusy | null;
  /** The id of the line that says why the buttons are off, while a force is in effect. */
  forcedNote: string | undefined;
  /** The workspace Settings is shown for, and the ids of the plugins added to it; null until they are listed. */
  workspace: string;
  added: AddedPlugins;
  onMakeDefault: (provider: string) => void;
  /** The page's Detect, offered on a row it can fix and in the row's right-click menu. */
  onDetect: () => void;
}) {
  const saving = () => props.busy?.kind === "default" && props.busy.provider === props.row.id;
  const models = () => modelsText(props.row);
  const fix = () => rowFix(props.row);
  /** Unlock, when the locked secret store hides the row's key: the secret it is asked for. */
  const unlockFix = () => {
    const f = fix();
    return f?.kind === "unlock" ? f : null;
  };
  /**
   * Where the row's API key is set: its plugin's settings when the plugin is added to the workspace
   * shown, else the plugin's page of the Marketplace, to add it first; that page too, under a name
   * true either way, when the plugins could not be listed. Null while they are being listed.
   */
  const keyLink = () => {
    const f = fix();
    if (f?.kind !== "key" || props.added === null) return null;
    const values = { provider: props.row.label };
    if (props.added === "unknown") return { href: storeHref(f.plugin, props.workspace), text: pt("fix.openPlugin"), label: pt("fix.openPluginLabel", values) };
    return props.added.has(f.plugin)
      ? { href: pluginSettingsHref(f.plugin, props.workspace), text: pt("fix.setKey"), label: pt("fix.setKeyLabel", values) }
      : { href: storeHref(f.plugin, props.workspace), text: pt("fix.addPlugin"), label: pt("fix.addPluginLabel", values) };
  };
  return (
    <li
      class={props.row.isDefault ? PV_ROW_DEFAULT : PV_ROW}
      data-provider={props.row.id}
      data-state={props.row.state}
      ref={(el) => {
        contextMenu(el, () => providerEntries(
          { busy: props.busy !== null, forced: props.view.forcedBy !== null, offersDefault: offersMakeDefault(props.view, props.row) },
          { detect: props.onDetect, makeDefault: () => { props.onMakeDefault(props.row.id); } },
        ));
      }}
    >
      <span class={cx(provDot(providerDot(props.row.id)), PV_DOT_PLACE)} aria-hidden="true" />
      <div class={NMAIN}>
        <div class={PV_NAME}>
          <b>{props.row.label}</b>
          <span class={BADGE_NON}>{kindLabel(props.row.kind)}</span>
          <Badge tone={STATE_TONE[props.row.state]}>{stateLabel(props.row.state)}</Badge>
          <Show when={props.row.isDefault}>
            <Badge tone="primary" icon="check">{pt("default.mark")}</Badge>
            <Show when={props.view.savedDefault === props.row.id}>
              <span class="text-xs text-muted">{pt("default.yours")}</span>
            </Show>
          </Show>
        </div>
        <Show when={problemLine(props.row)}>
          {(p) => <p class={PV_PROBLEM} title={props.row.detail} data-pv="problem">{p()}</p>}
        </Show>
        <Show when={detailLine(props.row)}>
          {(d) => <p class={PV_DETAIL} data-pv="detail">{d()}</p>}
        </Show>
        <Show when={adviceLine(props.row)}>
          {(a) => <p class={PV_LINE} data-pv="advice">{a()}</p>}
        </Show>
        <Show when={models()}>
          {(m) => <p class={PV_LINE} data-pv="models"><b>{pt("models")}</b> {m()}</p>}
        </Show>
        <Show when={reasonLine(props.row)}>
          {(r) => <p class={PV_LINE} data-pv="reason">{r()}</p>}
        </Show>
      </div>
      <Switch>
        <Match when={offersMakeDefault(props.view, props.row)}>
          <Button
            disabled={props.busy !== null || props.view.forcedBy !== null}
            aria-describedby={props.forcedNote}
            aria-label={pt("default.makeLabel", { provider: props.row.label })}
            data-make-default={props.row.id}
            onPress={() => { props.onMakeDefault(props.row.id); }}
          >
            {saving() ? pt("default.making") : pt("default.make")}
          </Button>
        </Match>
        <Match when={keyLink()}>
          {(link) => (
            <ButtonLink href={link().href} aria-label={link().label} data-set-key={props.row.id} onPress={(e) => { followLink(e, link().href); }}>
              {link().text}
            </ButtonLink>
          )}
        </Match>
        <Match when={unlockFix()}>
          {(f) => (
            <Button
              icon="lock"
              aria-label={pt("fix.unlockLabel", { provider: props.row.label })}
              data-unlock={props.row.id}
              onPress={() => { askUnlock({ plugin: props.row.label, secret: f().secret }); }}
            >
              {pt("fix.unlock")}
            </Button>
          )}
        </Match>
        <Match when={fix()?.kind === "detect"}>
          <Button
            icon="refresh-cw"
            disabled={props.busy !== null}
            aria-label={pt("fix.detectLabel", { provider: props.row.label })}
            data-detect-again={props.row.id}
            onPress={() => { props.onDetect(); }}
          >
            {props.busy?.kind === "detect" ? pt("detect.busy") : pt("fix.detect")}
          </Button>
        </Match>
      </Switch>
    </li>
  );
}

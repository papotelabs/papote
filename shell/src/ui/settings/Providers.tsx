// Settings › Agents & models › Providers (`/settings/agents/providers[?ws=<ws>]`; wiki: Providers,
// "Settings › Providers & models: the provider list and Detect"; mockup generic/providers.html, its
// Providers card). For this computer, every workspace: the snapshot picks the frame, and the
// workspace whose plugins say where a provider's API key is set (its plugin's settings when added
// there, else the Marketplace). The list comes from `providers.list` on open and on each
// reconnection, and from each `providers.changed` the server pushes while the page is shown; Detect
// (also offered as Detect again on a row it can fix) and Make default answer the new list too, and
// the agent chip's options follow app-wide (state/providers.ts, state/providersFollow.ts). Advanced,
// Add provider, Who runs on what and Usage & budget are not in this build. The tiers have their own
// page, Model tiers (Tiers.tsx), which reads them when it opens.

import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { For, Match, Show, Switch, createEffect, createMemo, on, onCleanup } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { bg } from "../../state/backgroundStrings";
import { trackBackground } from "../../state/backgroundTrack";
import { connection, messageOf } from "../../state/client";
import { pluginList, usePlugins } from "../../state/plugins";
import { pt } from "../../state/providerStrings";
import {
  actionErrorLine, addedPlugins, choiceLine, listErrorLine, createProvidersPage, detectAfterUnlock, detectedLine, forcedLine, offersAutomatic, unavailableDefaultLine,
} from "../../state/providers";
import { useSecrets } from "../../state/secrets";
import { Button, Glyph, Spinner } from "../lib";
import { LOADING_LINE, NOTICE, NOTICE_BAD } from "../look";
import { ProviderRow } from "./ProviderRow";
import { CARD, NOTE_LINE, PV_CHOICE, PV_DETECTED, PV_HEAD, PV_LIST, SETTINGS_MAIN } from "./look";
import { SettingsHead } from "./SettingsHead";
import { pageLabel } from "./settingsViewStrings";

const FORCED_NOTE_ID = "providers-forced";

export function Providers(props: { snapshot: WorkspaceSnapshot }) {
  const page = createProvidersPage({
    list: () => connection.request("providers.list", {}),
    // Each provider's program is run: told in the status bar's tray, for whoever leaves the page meanwhile.
    detect: () => trackBackground(bg("own.detectProviders"), () => connection.request("providers.detect", {})),
    setDefault: (provider) => connection.request("providers.setDefault", { provider }),
    messageOf,
  });
  // Listening before the first list is asked, so a change told meanwhile is not lost under it.
  onCleanup(connection.onProvidersChanged(page.take));
  page.load();
  // The sidecar may have started again with another environment: list what it has now.
  onCleanup(connection.onReady(page.load));
  // A row whose key the locked secret store hid: detected again once the store is unlocked, here
  // (a row's Unlock) or anywhere else.
  const secrets = useSecrets();
  createEffect(on(() => secrets().data?.status.locked, (now, before) => {
    if (detectAfterUnlock(before, now, page.state.view)) page.detect();
  }));

  const s = page.state;
  const detecting = () => s.busy?.kind === "detect";
  const forced = () => forcedLine(s.view?.forcedBy ?? null);
  const unavailable = () => (s.view === null ? null : unavailableDefaultLine(s.view));
  const automaticBusy = () => s.busy?.kind === "default" && s.busy.provider === null;
  const slug = () => props.snapshot.workspace.slug;
  const plugins = usePlugins(slug);
  /** The plugins added to the workspace shown, where a provider's key is set; null while they are listed, `unknown` when that failed. */
  const added = createMemo(() => {
    const data = plugins().data;
    return addedPlugins(plugins().status, data === undefined ? undefined : pluginList(data).filter((p) => p.added !== null).map((p) => p.id));
  });
  return (
    <div class={SETTINGS_MAIN} data-settings-page="providers">
      <SettingsHead title={pageLabel("agents/providers")} scope="all" scopeTitle={pt("page.scopeTitle")} lead={pt("page.lead")} />

      <section class={CARD} aria-labelledby="providers-h" id="providers">
        <div class={PV_HEAD}>
          <h2 id="providers-h">{pt("list.label")}</h2>
          <Button
            icon="refresh-cw"
            disabled={s.busy !== null || s.status === "loading"}
            aria-busy={detecting()}
            data-providers="detect"
            onPress={page.detect}
          >
            {detecting() ? pt("detect.busy") : pt("detect")}
          </Button>
          <output class={`block ${PV_DETECTED}`} data-providers="detected">
            <Show when={detecting()} fallback={detectedLine(s.view?.detectedAt ?? null)}>
              <Spinner label={pt("detect.busy")} />
            </Show>
          </output>
        </div>

        <Show when={s.actionError}>
          {(e) => <><p class={NOTICE_BAD} role="alert" data-view-error="providers-action">{actionErrorLine(e())}</p><InvestigateError surface="settings" area="Providers" message={actionErrorLine(e())} /></>}
        </Show>

        <Show when={s.view}>
          {(view) => (
            <div class={PV_CHOICE} data-providers="choice">
              <span class="min-inline-0 flex-[1_1_16rem]">{choiceLine(view())}</span>
              <Show when={offersAutomatic(view())}>
                <Button
                  disabled={s.busy !== null || view().forcedBy !== null}
                  aria-describedby={forced() === null ? undefined : FORCED_NOTE_ID}
                  data-providers="automatic"
                  onPress={() => { page.setDefault(null); }}
                >
                  {automaticBusy() ? pt("default.making") : pt("choice.toAutomatic")}
                </Button>
              </Show>
            </div>
          )}
        </Show>
        <Show when={forced()}>
          {(f) => <p class={NOTICE} id={FORCED_NOTE_ID} data-providers="forced">{f()}</p>}
        </Show>
        <Show when={unavailable()}>
          {(u) => <p class={NOTICE} data-providers="unavailable">{u()}</p>}
        </Show>

        <Switch>
          <Match when={s.status === "error" && s.view === null}>
            <div class={NOTICE_BAD} role="alert" data-view-error="providers">
              {listErrorLine(s.error)}{" "}
              <Button onPress={page.load}>{pt("retry")}</Button>
              <InvestigateError surface="settings" area="Providers" message={listErrorLine(s.error)} />
            </div>
          </Match>
          <Match when={s.view === null}>
            <output class={LOADING_LINE}>{pt("list.loading")}</output>
          </Match>
          <Match when={s.view?.providers.length === 0}>
            <p class="text-sm text-muted">{pt("list.empty")}</p>
          </Match>
          <Match when={s.view}>
            {(view) => (
              <ul class={PV_LIST} aria-label={pt("list.label")}>
                <For each={view().providers}>
                  {(row) => (
                    <ProviderRow
                      row={row}
                      view={view()}
                      busy={s.busy}
                      forcedNote={forced() === null ? undefined : FORCED_NOTE_ID}
                      workspace={slug()}
                      added={added()}
                      onMakeDefault={page.setDefault}
                      onDetect={page.detect}
                    />
                  )}
                </For>
              </ul>
            )}
          </Match>
        </Switch>

        <p class={NOTE_LINE} data-providers="env"><Glyph name="info" /><span>{pt("env.note")}</span></p>
        <p class={NOTE_LINE} data-providers="unsupported"><Glyph name="info" /><span>{pt("unsupported.note")}</span></p>
      </section>
    </div>
  );
}

// Settings › Providers & models (`/settings/providers[?ws=<ws>]`; wiki: Providers, "Settings ›
// Providers & models: the provider list and Detect"; mockup generic/providers.html, its Providers
// card). For this computer, every workspace: the snapshot only picks the frame. The list comes from
// `providers.list` on open and on each reconnection; Detect and Make default answer the new list,
// after which the agent chip's options are listed again (state/providers.ts). Advanced, Add provider,
// Who runs on what and Usage & budget are not in this build. The Tiers card is Tiers.tsx.

import { For, Match, Show, Switch, onCleanup } from "solid-js";
import { loadChoices } from "../../state/choices";
import { connection, messageOf } from "../../state/client";
import { pt } from "../../state/providerStrings";
import {
  actionErrorLine, choiceLine, listErrorLine, createProvidersPage, detectedLine, forcedLine, offersAutomatic, unavailableDefaultLine,
} from "../../state/providers";
import { Button, Glyph, Spinner } from "../lib";
import { LOADING_LINE, NOTICE, NOTICE_BAD } from "../look";
import { ProviderRow } from "./ProviderRow";
import { Tiers } from "./Tiers";
import { BADGE_NON, CARD, NOTE_LINE, PAGE_HEAD, PAGE_TITLE, PV_CHOICE, PV_DETECTED, PV_HEAD, PV_LIST, SETTINGS_MAIN } from "./look";

const FORCED_NOTE_ID = "providers-forced";

export function Providers() {
  const page = createProvidersPage({
    list: () => connection.request("providers.list", {}),
    detect: () => connection.request("providers.detect", {}),
    setDefault: (provider) => connection.request("providers.setDefault", { provider }),
    changed: loadChoices,
    messageOf,
  });
  page.load();
  // The sidecar may have started again with another environment: list what it has now.
  onCleanup(connection.onReady(page.load));

  const s = page.state;
  const detecting = () => s.busy?.kind === "detect";
  const forced = () => forcedLine(s.view?.forcedBy ?? null);
  const unavailable = () => (s.view === null ? null : unavailableDefaultLine(s.view));
  // The providers offered and their models: the Tiers card reads again when they change.
  const offeredKey = () => (s.view === null ? null : JSON.stringify(s.view.providers.map((p) => [p.id, p.state, p.models.map((m) => m.id)])));
  const automaticBusy = () => s.busy?.kind === "default" && s.busy.provider === null;

  return (
    <div class={SETTINGS_MAIN} data-settings-page="providers">
      <div class={PAGE_HEAD}>
        <div class={PAGE_TITLE}>
          <h1>{pt("page.title")}</h1>
          <span class={BADGE_NON} title={pt("page.scopeTitle")}>{pt("page.scope")}</span>
        </div>
        <p>{pt("page.lead")}</p>
      </div>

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
          {(e) => <p class={NOTICE_BAD} role="alert" data-view-error="providers-action">{actionErrorLine(e())}</p>}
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

      <Tiers stamp={offeredKey()} />
    </div>
  );
}

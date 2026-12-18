// Settings › Agents & models › Model tiers (`/settings/agents/model-tiers`; wiki: Providers, Tiers):
// the page, and its Tiers card: per provider offered, one row per tier (Fast, Balanced, Best) with a
// select of the provider's models, Papote's default as the first option ("Default: Sonnet 5.5":
// choosing it clears the person's own choice), and a note saying whose choice runs, or which tier
// stands in for an unmapped one. A change is saved at once (`providers.setTier`); the Agent defaults
// page is told. The card reads the tiers when it opens and on each reconnection, so it shows what a
// Detect on the Providers page changed. The mockup does not draw this card; this build departs from none.

import type { ProviderTiers } from "@bindings/ProviderTiers";
import type { Tier } from "@bindings/Tier";
import type { TierRow } from "@bindings/TierRow";
import { For, Match, Show, Switch, createEffect, on, onCleanup } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { choices } from "../../state/choices";
import { connection, messageOf } from "../../state/client";
import { pt } from "../../state/providerStrings";
import { createTiersPage, savedIsGone, tierChoices, tierErrorLine, tierName, tierNote, tiersChanged } from "../../state/tiers";
import { Button, Select } from "../lib";
import { LOADING_LINE, NOTICE_BAD } from "../look";
import { CARD, SETTINGS_MAIN, TV_ERR, TV_NAME, TV_NOTE, TV_NOTE_BAD, TV_PROVIDER, TV_ROW, TV_TIER } from "./look";
import { SettingsHead } from "./SettingsHead";
import { pageLabel, sv } from "./settingsViewStrings";

/** The page: for this computer, every workspace (the snapshot Settings passes only picks the frame). */
export function ModelTiers() {
  return (
    <div class={SETTINGS_MAIN} data-settings-page="model-tiers">
      <SettingsHead title={pageLabel("agents/model-tiers")} scope="all" scopeTitle={pt("page.scopeTitle")} lead={sv("lead.agents/model-tiers")} />
      <Tiers stamp={null} />
    </div>
  );
}

export function Tiers(props: {
  /**
   * The providers offered, as a key, for a page that also lists them; null on a page that does
   * not. The tiers are read at mount and on each reconnection; afterwards only a change of the
   * list (Detect, a new default) reads them again: its first reading is no change, so the tiers
   * are not asked for twice.
   */
  stamp: string | null;
}) {
  const page = createTiersPage({
    list: () => connection.request("providers.tiers", {}),
    setTier: (provider, tier, model) => connection.request("providers.setTier", { provider, tier, model }),
    changed: tiersChanged,
    messageOf,
  });
  page.load();
  onCleanup(connection.onReady(page.load));
  createEffect(on(() => props.stamp, (now, before) => { if (before != null && now !== before) page.load(); }, { defer: true }));
  const s = page.state;

  return (
    <section class={CARD} aria-labelledby="tiers-h" id="tiers" data-providers="tiers">
      <h2 id="tiers-h">{pt("tiers.title")}</h2>
      <p class={TV_NOTE}>{pt("tiers.lead")}</p>
      <Switch>
        <Match when={s.status === "error" && s.view === null}>
          <div class={NOTICE_BAD} role="alert" data-view-error="tiers">
            {pt("tiers.error", { error: stripTrailingDots((s.error ?? "").trim()) })} <Button onPress={page.load}>{pt("retry")}</Button>
            <InvestigateError surface="settings" area="Providers: tiers" message={pt("tiers.error", { error: stripTrailingDots((s.error ?? "").trim()) })} />
          </div>
        </Match>
        <Match when={s.view === null}>
          <output class={LOADING_LINE}>{pt("tiers.loading")}</output>
        </Match>
        <Match when={s.view?.providers.length === 0}>
          <p class="text-sm text-muted">{pt("tiers.empty")}</p>
        </Match>
        <Match when={s.view}>
          {(view) => (
            <ul class="m-0 list-none p-0">
              <For each={view().providers}>
                {(provider) => <ProviderTierRows provider={provider} busy={s.busy} error={s.actionError} onSet={page.set} />}
              </For>
            </ul>
          )}
        </Match>
      </Switch>
    </section>
  );
}

/** The text without its trailing full stops (a loop: a regex here backtracks on a long run of dots). */
function stripTrailingDots(text: string): string {
  let end = text.length;
  while (end > 0 && text[end - 1] === ".") end -= 1;
  return text.slice(0, end);
}

function ProviderTierRows(props: {
  provider: ProviderTiers;
  busy: { provider: string; tier: Tier } | null;
  error: { provider: string; tier: Tier; message: string } | null;
  onSet: (provider: string, tier: Tier, model: string | null) => void;
}) {
  return (
    <li class={TV_PROVIDER} data-tiers-provider={props.provider.provider}>
      <div class={TV_NAME}><b>{props.provider.label}</b></div>
      <Show when={props.provider.noneMapped}>
        <output class={`block ${TV_NOTE_BAD}`} data-tiers="none-mapped">{pt("tiers.noneMapped", { provider: props.provider.label })}</output>
      </Show>
      <For each={props.provider.tiers}>
        {(row) => (
          <TierLine
            provider={props.provider}
            row={row}
            saving={props.busy?.provider === props.provider.provider && props.busy.tier === row.tier}
            disabled={props.busy !== null}
            error={props.error?.provider === props.provider.provider && props.error.tier === row.tier ? props.error.message : null}
            onSet={(model) => { props.onSet(props.provider.provider, row.tier, model); }}
          />
        )}
      </For>
    </li>
  );
}

function TierLine(props: {
  provider: ProviderTiers;
  row: TierRow;
  saving: boolean;
  disabled: boolean;
  error: string | null;
  onSet: (model: string | null) => void;
}) {
  const options = () => choices.options;
  let select: HTMLSelectElement | undefined;
  // A refused change leaves the select on what is saved.
  createEffect(() => { if (props.error !== null && select) select.value = props.row.saved ?? ""; });
  const note = () => tierNote(options(), props.provider, props.row);
  const pending = () => props.row.model === null || savedIsGone(options(), props.provider.provider, props.row);
  return (
    <div class={TV_ROW} data-tier={props.row.tier} data-tier-saved={props.row.saved === null ? undefined : ""}>
      <span class={TV_TIER}>{tierName(props.row.tier)}</span>
      <Select
        ref={(el: HTMLSelectElement) => { select = el; }}
        aria-label={pt("tiers.select", { tier: tierName(props.row.tier), provider: props.provider.label })}
        data-tier-select={props.row.tier}
        disabled={props.disabled}
        value={props.row.saved ?? ""}
        options={tierChoices(options(), props.provider, props.row)}
        onChange={(v) => { props.onSet(v === "" ? null : v); }}
      />
      <span class={pending() ? TV_NOTE_BAD : TV_NOTE} data-tier-note="">
        <Show when={props.saving} fallback={note()}>{pt("tiers.saving")}</Show>
      </span>
      <Show when={props.error}>
        {(message) => <><p class={TV_ERR} role="alert" data-view-error="tier">{tierErrorLine(props.provider.label, props.row.tier, message())}</p><InvestigateError surface="settings" area="Providers: tiers" message={tierErrorLine(props.provider.label, props.row.tier, message())} /></>}
      </Show>
    </div>
  );
}

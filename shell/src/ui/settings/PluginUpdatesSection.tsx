// Settings › Marketplace › Advanced › Plugin updates and Check for updates (mockup
// settings-marketplace's `#pol-h` and `#chk-h`): the one instance-wide policy and when the sources
// are checked, saved with `plugin.updateSettings`, and Check now (`plugin.sourceCheck`), with when
// a source was last checked, as the source rows say it (a folder's read counts), and how many
// updates there are (`plugin.updates`). The server applies
// updates itself as the policy says (step 11); each choice's hint says what it does.

import type { PluginUpdatePolicy } from "@bindings/PluginUpdatePolicy";
import { Show, createSignal } from "solid-js";
import { checkSourcesNow, saveUpdateSettings, sourcesState } from "../../state/pluginSources";
import { pluginUpdates } from "../../state/pluginUpdates";
import { lastCheckedOf } from "../../state/sourceRows";
import { sx } from "../../state/sourceStrings";
import { relativeTime } from "../../state/updates";
import { checkedLine } from "../../state/updateStrip";
import { Button, RadioGroup, SwitchControl, type FullChoice } from "../lib";
import { AdvancedSection } from "./Advanced";
import { SETROW } from "./look";
import { MK_RADIO, MK_ROW_ERR } from "./marketLook";
import { NMAIN, NMETA } from "../look";

const POLICIES: readonly PluginUpdatePolicy[] = ["ask", "patch-security", "all-compatible", "never"];

const CHOICES: FullChoice[] = POLICIES.map((p) => ({
  value: p,
  label: sx(`pol.${p}`),
  detail: sx(`pol.${p}.hint`),
  badge: p === "ask" ? sx("pol.default") : undefined,
}));

function policyOf(value: string): PluginUpdatePolicy | null {
  return POLICIES.find((p) => p === value) ?? null;
}

/** `now`: the clock the page ticks (MarketplaceAdvanced), so "checked 3 min ago" moves on. */
export function PluginUpdatesSection(props: { now: number }) {
  const updates = () => sourcesState.updates;
  const off = () => updates() === null || sourcesState.settingsBusy;
  /** When Check now was last pressed. */
  const [pressedAt, setPressedAt] = createSignal(0);
  return (
    <>
      <AdvancedSection id="pol" title={sx("pol.title")}>
        <p class="text-xs text-muted">{sx("pol.lede")}</p>
        <RadioGroup
          class={MK_RADIO}
          aria-labelledby="pol-h"
          data-setting="update-policy"
          value={updates()?.policy}
          options={CHOICES}
          disabled={off()}
          onChange={(v) => {
            const policy = policyOf(v);
            if (policy !== null) void saveUpdateSettings({ policy });
          }}
        />
        <p class="text-xs text-muted">{sx("pol.rules")}</p>
      </AdvancedSection>
      <AdvancedSection id="chk" title={sx("chk.title")}>
        <div class={SETROW}>
          <div class={NMAIN}><b>{sx("chk.start")}</b></div>
          <SwitchControl
            checked={updates()?.checkAtStart ?? false}
            disabled={off()}
            labelHidden
            label={sx("chk.startLabel")}
            data-setting="check-at-start"
            onChange={(checkAtStart) => void saveUpdateSettings({ checkAtStart })}
          />
        </div>
        <div class={SETROW}>
          <div class={NMAIN}>
            <b>{sx("chk.daily")}</b>
            <span class={NMETA}>{sx("chk.dailyMeta")}</span>
          </div>
          <SwitchControl
            checked={updates()?.checkDaily ?? false}
            disabled={off()}
            labelHidden
            label={sx("chk.dailyLabel")}
            data-setting="check-daily"
            onChange={(checkDaily) => void saveUpdateSettings({ checkDaily })}
          />
        </div>
        <div class={SETROW}>
          <div class={NMAIN}>
            <b>{sx("chk.now")}</b>
            <span class={NMETA} data-part="checked-line">{checkedLine(lastCheckedOf(sourcesState.sources), pluginUpdates.checkedAt, pluginUpdates.offers.length, (ms) => relativeTime(ms, props.now))}</span>
            {/* Until a check ends after the press: then the line above has moved on. */}
            <Show when={sourcesState.checkStarted && (pluginUpdates.checkedAt ?? 0) < pressedAt()}>
              <output class={NMETA}>{sx("chk.started")}</output>
            </Show>
          </div>
          <Button
            disabled={off()}
            aria-busy={sourcesState.settingsBusy ? "true" : undefined}
            data-action="check-sources"
            onPress={() => { setPressedAt(Date.now()); void checkSourcesNow(); }}
          >
            {sourcesState.settingsBusy ? sx("chk.checking") : sx("chk.nowButton")}
          </Button>
        </div>
        <Show when={sourcesState.settingsError}>
          {(text) => <p class={MK_ROW_ERR} role="alert" data-part="settings-error">{text()}</p>}
        </Show>
      </AdvancedSection>
    </>
  );
}

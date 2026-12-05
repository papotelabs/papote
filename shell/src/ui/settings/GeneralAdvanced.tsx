// Settings › General › Advanced: how Papote updates itself (wiki: Updates and distribution ›
// Where it shows). Instance-wide, kept apart from the plugins' policy in Marketplace › Advanced.
// Each choice is saved through `update_settings_set` as soon as it changes.

import type { UpdateSettings } from "@bindings/UpdateSettings";
import type { Tone } from "@papote/plugin";
import { Match, Show, Switch } from "solid-js";
import { followLink, settingsHref } from "../../state/router";
import { updates } from "../../state/updateClient";
import { updateSettingsHint } from "../../state/updates";
import { Advanced, AdvancedSection } from "./Advanced";
import { Glyph, RadioGroup } from "../lib";
import { GU_RADIO_NOTE, NOTE_LINE } from "./look";
import { LOADING_LINE, NOTICE_BAD } from "../look";

interface Choice<V extends string> {
  value: V;
  label: string;
  hint?: string;
  badge?: string;
  badgeTone?: Tone;
}

const CHANNELS: Choice<UpdateSettings["channel"]>[] = [
  { value: "stable", label: "Stable", hint: "Tested releases.", badge: "default" },
  {
    value: "beta",
    label: "Beta",
    hint: "New features a few weeks early; may have bugs. Back on Stable, you wait for the next stable release.",
    badge: "beta", badgeTone: "warning",
  },
];

const CHECKS: Choice<UpdateSettings["check"]>[] = [
  { value: "start-and-daily", label: "At start and daily", badge: "default" },
  { value: "manual", label: "Only when I click Check now" },
];

const INSTALLS: Choice<UpdateSettings["install"]>[] = [
  { value: "ask", label: "Ask me", hint: "Papote tells you; you choose when.", badge: "default" },
  { value: "on-quit", label: "When I quit Papote", hint: "It installs as Papote closes, and starts on the new version." },
];

export function GeneralAdvanced(props: { workspace: string }) {
  const marketplace = () => settingsHref("marketplace", props.workspace);
  return (
    <Show when={updates.state.desktop}>
      <Advanced hint={updates.state.settings ? updateSettingsHint(updates.state.settings) : "update channel, checks, installs"}>
        <Switch fallback={<output class={LOADING_LINE}>Reading the update settings…</output>}>
          <Match when={updates.state.settings}>{(settings) => <UpdateSettingsForm settings={settings()} />}</Match>
          <Match when={updates.state.settingsError}>
            {(err) => <div class={NOTICE_BAD} role="alert">The update settings could not be read: {err()}</div>}
          </Match>
        </Switch>
        <div class={NOTE_LINE}>
          <Glyph name="package" />
          <span>
            Plugin updates have their own policy in{" "}
            <a href={marketplace()} data-link="marketplace-advanced" onClick={(e) => { followLink(e, marketplace()); }}>
              Marketplace › Advanced
            </a>.
          </span>
        </div>
      </Advanced>
    </Show>
  );
}

/** The three choices, each saved as soon as it changes, and why the last save was refused. */
function UpdateSettingsForm(props: { settings: UpdateSettings }) {
  const save = (change: Partial<UpdateSettings>) => void updates.saveSettings({ ...props.settings, ...change });
  return (
    <>
      <Show when={updates.state.settingsError}>
        {(err) => <div class={NOTICE_BAD} role="alert" data-part="update-settings-error">Not saved: {err()}</div>}
      </Show>
      <AdvancedSection id="ch" title="Update channel">
        <Radios name="update-channel" labelledBy="ch-h" choices={CHANNELS} value={props.settings.channel}
          saving={updates.state.savingSettings} onChange={(channel) => { save({ channel }); }} />
        <p class={GU_RADIO_NOTE}>From the Papote release repository, signed with Papote's release key.</p>
      </AdvancedSection>
      <AdvancedSection id="chk" title="Check for Papote updates">
        <Radios name="update-check" labelledBy="chk-h" choices={CHECKS} value={props.settings.check}
          saving={updates.state.savingSettings} onChange={(check) => { save({ check }); }} />
      </AdvancedSection>
      <AdvancedSection id="inst" title="Install updates">
        <Radios name="update-install" labelledBy="inst-h" choices={INSTALLS} value={props.settings.install}
          saving={updates.state.savingSettings} onChange={(install) => { save({ install }); }} />
      </AdvancedSection>
    </>
  );
}

function Radios<V extends string>(props: {
  name: string;
  labelledBy: string;
  choices: Choice<V>[];
  value: V;
  onChange: (value: V) => void;
  /** A save is under way: the choices wait. */
  saving: boolean;
}) {
  return (
    <RadioGroup
      aria-labelledby={props.labelledBy}
      aria-busy={props.saving}
      data-setting={props.name}
      value={props.value}
      options={props.choices.map((c) => ({ value: c.value, label: c.label, detail: c.hint, badge: c.badge, badgeTone: c.badgeTone }))}
      disabled={props.saving}
      onChange={(value) => {
        const chosen = props.choices.find((c) => c.value === value);
        if (chosen) props.onChange(chosen.value);
      }}
    />
  );
}

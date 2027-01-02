// Settings › Papote › Updates › Advanced: how Papote updates itself (wiki: Updates and distribution ›
// Where it shows). Instance-wide, kept apart from the plugins' policy in Marketplace › Advanced.
// Each choice is saved through `update_settings_set` as soon as it changes.

import type { UpdateSettings } from "@bindings/UpdateSettings";
import type { Tone } from "@papote/plugin";
import { Match, Show, Switch } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { followLink, marketplaceHref } from "../../state/router";
import { updates } from "../../state/updateClient";
import { updateSettingsHint } from "../../state/updates";
import { Advanced, AdvancedSection } from "./Advanced";
import { Glyph, RadioGroup } from "../lib";
import { GU_RADIO_NOTE, NOTE_LINE } from "./look";
import { LOADING_LINE, NOTICE_BAD } from "../look";
import { gs, gsAround } from "./generalStrings";

interface Choice<V extends string> {
  value: V;
  label: string;
  hint?: string;
  badge?: string;
  badgeTone?: Tone;
}

const CHANNELS: Choice<UpdateSettings["channel"]>[] = [
  { value: "stable", label: gs("channel.stable"), hint: gs("channel.stable.hint"), badge: gs("adv.default") },
  { value: "beta", label: gs("channel.beta"), hint: gs("channel.beta.hint"), badge: gs("channel.beta.badge"), badgeTone: "warning" },
];

const CHECKS: Choice<UpdateSettings["check"]>[] = [
  { value: "start-and-daily", label: gs("check.start-and-daily"), badge: gs("adv.default") },
  { value: "manual", label: gs("check.manual") },
];

const INSTALLS: Choice<UpdateSettings["install"]>[] = [
  { value: "ask", label: gs("install.ask"), hint: gs("install.ask.hint"), badge: gs("adv.default") },
  { value: "on-quit", label: gs("install.on-quit"), hint: gs("install.on-quit.hint") },
];

export function GeneralAdvanced(props: { workspace: string }) {
  const marketplace = () => marketplaceHref(props.workspace);
  const pluginsLine = () => gsAround("adv.plugins", "link");
  return (
    <Show when={updates.state.desktop}>
      <Advanced keep="general" hint={updates.state.settings ? updateSettingsHint(updates.state.settings) : gs("adv.hint")}>
        <Switch fallback={<output class={LOADING_LINE}>{gs("adv.loading")}</output>}>
          <Match when={updates.state.settings}>{(settings) => <UpdateSettingsForm settings={settings()} />}</Match>
          <Match when={updates.state.settingsError}>
            {(err) => <><div class={NOTICE_BAD} role="alert">{gs("adv.readFailed", { message: err() })}</div><InvestigateError surface="settings" area="General: updates" message={gs("adv.readFailed", { message: err() })} /></>}
          </Match>
        </Switch>
        <div class={NOTE_LINE}>
          <Glyph name="package" />
          <span>
            {pluginsLine()[0]}
            <a href={marketplace()} data-link="marketplace-advanced" onClick={(e) => { followLink(e, marketplace()); }}>
              {gs("adv.pluginsLink")}
            </a>
            {pluginsLine()[1]}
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
        {(err) => <><div class={NOTICE_BAD} role="alert" data-part="update-settings-error">{gs("adv.notSaved", { message: err() })}</div><InvestigateError surface="settings" area="General: updates" message={gs("adv.notSaved", { message: err() })} /></>}
      </Show>
      <AdvancedSection id="ch" title={gs("channel.title")}>
        <Radios name="update-channel" labelledBy="ch-h" choices={CHANNELS} value={props.settings.channel}
          saving={updates.state.savingSettings} onChange={(channel) => { save({ channel }); }} />
        <p class={GU_RADIO_NOTE}>{gs("channel.note")}</p>
      </AdvancedSection>
      <AdvancedSection id="chk" title={gs("check.title")}>
        <Radios name="update-check" labelledBy="chk-h" choices={CHECKS} value={props.settings.check}
          saving={updates.state.savingSettings} onChange={(check) => { save({ check }); }} />
      </AdvancedSection>
      <AdvancedSection id="inst" title={gs("install.title")}>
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

// Settings › Notifications › Advanced (mockup generic/notifications.html): the window's corner the
// toasts appear in (not in the mockup: asked for later), how long a toast stays, Do not disturb by itself (every night 22:00–8:00; let "needs you" through), and whether
// a desktop notification shows the text. The on/off choices are switches, as above Advanced.

import { Show, createUniqueId } from "solid-js";
import { formatHour } from "../../state/format";
import {
  DEFAULT_PREFS,
  NIGHT_FROM,
  NIGHT_TO,
  notificationPrefs,
  TOAST_DURATIONS,
  TOAST_POSITIONS,
  TOAST_SECONDS_MAX,
  TOAST_SECONDS_MIN,
  type NotificationPrefs,
  type ToastDuration,
  type ToastPosition,
} from "../../state/notificationPrefs";
import { DURATION_LABELS, POSITION_LABELS, ns } from "../../state/notificationStrings";
import { Glyph, RadioGroup, Slider, SwitchControl, type FullChoice } from "../lib";
import { NMAIN, NMETA } from "../look";
import { Advanced, AdvancedSection } from "./Advanced";
import { BADGE_NON, NOTE_LINE, SETROW } from "./look";
import { SUB } from "./notificationsLook";

const DURATION_OPTIONS: FullChoice[] = TOAST_DURATIONS.map((d) => ({
  value: d,
  label: DURATION_LABELS[d].label,
  detail: DURATION_LABELS[d].detail || undefined,
  badge: d === "all-10s" ? ns("default") : undefined,
}));

function isDuration(value: string): value is ToastDuration {
  return (TOAST_DURATIONS as readonly string[]).includes(value);
}

const POSITION_OPTIONS: FullChoice[] = TOAST_POSITIONS.map((v) => ({
  value: v,
  label: POSITION_LABELS[v],
  badge: v === DEFAULT_PREFS.toastPosition ? ns("default") : undefined,
}));

function isPosition(value: string): value is ToastPosition {
  return (TOAST_POSITIONS as readonly string[]).includes(value);
}

/** An on/off choice as the page's others are drawn: its words, then its switch at the row's end. */
function SwitchRow(props: { label: string; detail?: string; badge: string; setting: string; checked: boolean; onChange: (on: boolean) => void }) {
  const hint = createUniqueId();
  return (
    <div class={SETROW}>
      <div class={NMAIN}>
        <span><b>{props.label}</b> <span class={BADGE_NON}>{props.badge}</span></span>
        <Show when={props.detail}>{(d) => <span class={NMETA} id={hint}>{d()}</span>}</Show>
      </div>
      <SwitchControl
        labelHidden
        label={props.label}
        aria-describedby={props.detail === undefined ? undefined : hint}
        data-setting={props.setting}
        checked={props.checked}
        onChange={props.onChange}
      />
    </div>
  );
}

export function NotificationAdvanced(props: { change: (fn: (p: NotificationPrefs) => void) => void }) {
  const p = notificationPrefs;
  return (
    <Advanced id="notifications-advanced" keep="notifications" hint={ns("adv.hint")}>
      <AdvancedSection id="nt-position" title={ns("adv.position")}>
        <RadioGroup
          label={ns("adv.position")}
          aria-describedby="nt-position-note"
          data-setting="toastPosition"
          value={p.toastPosition}
          options={POSITION_OPTIONS}
          onChange={(v) => { if (isPosition(v)) props.change((x) => { x.toastPosition = v; }); }}
        />
        <p class={SUB} id="nt-position-note">{ns("adv.positionNote")}</p>
      </AdvancedSection>
      <AdvancedSection id="nt-duration" title={ns("adv.duration")}>
        <RadioGroup
          label={ns("adv.duration")}
          data-setting="toastDuration"
          value={p.toastDuration}
          options={DURATION_OPTIONS}
          onChange={(v) => { if (isDuration(v)) props.change((x) => { x.toastDuration = v; }); }}
        />
        <label class="flex items-center gap-3 text-sm">
          <span>{ns("adv.seconds")}</span>
          <Slider
            label={ns("adv.seconds")}
            data-setting="toastSeconds"
            min={TOAST_SECONDS_MIN}
            max={TOAST_SECONDS_MAX}
            value={p.toastSeconds}
            disabled={p.toastDuration === "stay"}
            onChange={(v) => { props.change((x) => { x.toastSeconds = v; }); }}
          />
          <span class="tabular-nums" aria-hidden="true">{p.toastSeconds} s</span>
        </label>
        <p class={SUB}>{ns("adv.durationNote")}</p>
      </AdvancedSection>
      <AdvancedSection id="nt-schedule" title={ns("adv.schedule")}>
        <SwitchRow
          label={ns("adv.nightly", { start: formatHour(NIGHT_FROM), end: formatHour(NIGHT_TO) })}
          badge={ns("defaultOff")}
          setting="nightly"
          checked={p.nightly}
          onChange={(on) => { props.change((x) => { x.nightly = on; }); }}
        />
        <SwitchRow
          label={ns("adv.through")}
          detail={ns("adv.throughDetail")}
          badge={ns("defaultOff")}
          setting="needsYouThrough"
          checked={p.needsYouThrough}
          onChange={(on) => { props.change((x) => { x.needsYouThrough = on; }); }}
        />
      </AdvancedSection>
      <AdvancedSection id="nt-desktop" title={ns("adv.desktop")}>
        <SwitchRow
          label={ns("adv.showText")}
          detail={ns("adv.showTextDetail")}
          badge={ns("default")}
          setting="showText"
          checked={p.showText}
          onChange={(on) => { props.change((x) => { x.showText = on; }); }}
        />
        <p class={SUB}>{ns("adv.system")}</p>
      </AdvancedSection>
      <div class={NOTE_LINE}>
        <Glyph name="lock" />
        <span>{ns("adv.keep")}</span>
      </div>
    </Advanced>
  );
}

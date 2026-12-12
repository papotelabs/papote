// Settings › Notifications › Advanced (mockup generic/notifications.html): how long a toast
// stays, Do not disturb by itself (every night 22:00–8:00; let "needs you" through), and whether
// a desktop notification shows the text.

import {
  notificationPrefs,
  TOAST_DURATIONS,
  TOAST_SECONDS_MAX,
  TOAST_SECONDS_MIN,
  type NotificationPrefs,
  type ToastDuration,
} from "../../state/notificationPrefs";
import { DURATION_LABELS, ns } from "../../state/notificationStrings";
import { Checkbox, Glyph, RadioGroup, Slider, type FullChoice } from "../lib";
import { Advanced, AdvancedSection } from "./Advanced";
import { NOTE_LINE } from "./look";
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

export function NotificationAdvanced(props: { change: (fn: (p: NotificationPrefs) => void) => void }) {
  const p = notificationPrefs;
  return (
    <Advanced id="notifications-advanced" hint={ns("adv.hint")}>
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
        <div class="flex flex-col gap-2">
          <Checkbox
            label={ns("adv.nightly")}
            badge={ns("defaultOff")}
            data-setting="nightly"
            checked={p.nightly}
            onChange={(on) => { props.change((x) => { x.nightly = on; }); }}
          />
          <Checkbox
            label={ns("adv.through")}
            detail={ns("adv.throughDetail")}
            badge={ns("defaultOff")}
            data-setting="needsYouThrough"
            checked={p.needsYouThrough}
            onChange={(on) => { props.change((x) => { x.needsYouThrough = on; }); }}
          />
        </div>
      </AdvancedSection>
      <AdvancedSection id="nt-desktop" title={ns("adv.desktop")}>
        <Checkbox
          label={ns("adv.showText")}
          detail={ns("adv.showTextDetail")}
          badge={ns("default")}
          data-setting="showText"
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

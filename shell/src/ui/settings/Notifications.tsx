// Settings › Notifications (`/settings/notifications`; row 190, D4; mockup
// generic/notifications.html at its approved defaults): Do not disturb, what reaches the person
// per kind (NotificationKinds.tsx), in a browser tab of a remote Papote the notifications on this
// device (NotificationDevice.tsx, Web Push), the sounds' volume and when they play, each
// workspace's level, and Advanced (NotificationAdvanced.tsx). Kept on this computer in the webview's storage, shared
// by every window of this Papote (state/notificationPrefs.ts); a choice holds at once, no Save.

import { For, Show, createSignal } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { formatHour, formatTime as clockTime } from "../../state/format";
import { workspaces } from "../../state/client";
import { keptRead, keptSignal } from "../../state/kept";
import {
  NIGHT_FROM,
  NIGHT_TO,
  WORKSPACE_MODES,
  dndForAnHour,
  dndUntilClock,
  dndUntilTomorrow,
  notificationPrefs,
  updatePrefs,
  withWorkspaceMode,
  type NotificationPrefs,
  type WorkspaceMode,
} from "../../state/notificationPrefs";
import { MODE_LABELS, ns } from "../../state/notificationStrings";
import { dndUntilNow, notificationClock } from "../../state/notifications";
import { WorkspaceAvatar } from "../brand/Avatar";
import { Button, Glyph, Select, Slider, SwitchControl, TextField, type Choice } from "../lib";
import { FORM_ERROR, NMAIN, NMETA } from "../look";
import { CARD, NOTE_LINE, SETROW, SETTINGS_MAIN } from "./look";
import { SettingsHead } from "./SettingsHead";
import { pageLabel } from "./settingsViewStrings";
import { NotificationAdvanced } from "./NotificationAdvanced";
import { NotificationDevice } from "./NotificationDevice";
import { NotificationKinds } from "./NotificationKinds";
import { DND_OFF, DND_ON, DND_UNTIL, LINE, SUB, VOLUME, VOLUME_OUT, WS_ITEM, WS_LIST } from "./notificationsLook";

const MODE_OPTIONS: Choice[] = WORKSPACE_MODES.map((m) => ({ value: m, label: MODE_LABELS[m] }));

function isMode(value: string): value is WorkspaceMode {
  return (WORKSPACE_MODES as readonly string[]).includes(value);
}

// Takes no snapshot: the preferences are the same in every workspace (Settings passes one; it is unused).
export function Notifications() {
  const [unsaved, setUnsaved] = createSignal(false);
  const change = (fn: (p: NotificationPrefs) => void) => { setUnsaved(!updatePrefs(fn)); };
  return (
    <div class={SETTINGS_MAIN} data-settings-page="notifications">
      <SettingsHead title={pageLabel("papote/notifications")} scope="all" scopeTitle={ns("page.badgeTip")} lead={ns("page.intro")} />
      <Show when={unsaved()}>
        <p class={FORM_ERROR} role="alert" data-save-error="notifications">{ns("unsaved")}</p>
        <InvestigateError surface="settings" area="Notifications" message={ns("unsaved")} />
      </Show>
      <DoNotDisturb change={change} />
      <NotificationKinds change={change} />
      <NotificationDevice />
      <Sounds change={change} />
      <WorkspaceLevels change={change} />
      <NotificationAdvanced change={change} />
      <div class={NOTE_LINE}>
        <Glyph name="lock" />
        <span>{ns("local")}</span>
      </div>
    </div>
  );
}

type Change = (fn: (p: NotificationPrefs) => void) => void;

/** The time Until a time starts with; one typed stays, on this machine, until Do not disturb is turned on with it. */
const DND_TIME = "17:00";
const dndTime = keptSignal("settings.notifications.dndTime", DND_TIME, keptRead.text(16), { draft: true });

/** Off, with For 1 hour, Until 8:00 tomorrow and Until a time; or on until a time, with Turn off. */
function DoNotDisturb(props: { change: Change }) {
  const [time, setTime] = dndTime;
  const [bad, setBad] = createSignal(false);
  const until = (at: number) => { props.change((p) => { p.dndUntil = at; }); };
  const onUntil = () => {
    const at = dndUntilClock(time(), Date.now());
    setBad(at === null);
    if (at === null) return;
    until(at);
    setTime(DND_TIME);
  };
  /** Do not disturb holds only by the nightly schedule: Turn off cannot stop that one. */
  const nightlyOnly = () => {
    const manual = notificationPrefs.dndUntil;
    return manual === null || manual <= notificationClock();
  };
  return (
    <section class={CARD} id="notifications-dnd" aria-labelledby="nt-dnd-h">
      <h2 id="nt-dnd-h">{ns("dnd.title")}</h2>
      <Show
        when={dndUntilNow()}
        fallback={
          <div class={DND_OFF} data-dnd="off">
            <span class="text-muted">{ns("dnd.off")}</span>
            <span class="flex-1" />
            <Button data-action="dnd-hour" onPress={() => { until(dndForAnHour(Date.now())); }}>{ns("dnd.hour")}</Button>
            <Button data-action="dnd-tomorrow" onPress={() => { until(dndUntilTomorrow(Date.now())); }}>{ns("dnd.tomorrow", { time: formatHour(NIGHT_TO) })}</Button>
            <span class={DND_UNTIL}>
              <span class="text-xs text-muted" aria-hidden="true">{ns("dnd.untilLabel")}</span>
              <TextField
                type="time"
                aria-label={ns("dnd.untilField")}
                data-setting="dndUntilTime"
                value={time()}
                aria-invalid={bad() ? "true" : undefined}
                onInput={(v) => { setTime(v); setBad(false); }}
                onSubmit={onUntil}
              />
              <Button data-action="dnd-until" onPress={onUntil}>{ns("dnd.turnOn")}</Button>
            </span>
          </div>
        }
      >
        {(end) => (
          <div class={DND_ON} data-dnd="on">
            <Glyph name="moon" />
            <b>{nightlyOnly() ? ns("dnd.nightly", { time: clockTime(end()), start: formatHour(NIGHT_FROM) }) : ns("dnd.on", { time: clockTime(end()) })}</b>
            <span class="flex-1" />
            <Show when={!nightlyOnly()}>
              <Button data-action="dnd-off" onPress={() => { props.change((p) => { p.dndUntil = null; }); }}>{ns("dnd.turnOff")}</Button>
            </Show>
          </div>
        )}
      </Show>
      <Show when={bad()}><p class={FORM_ERROR} role="alert">{ns("dnd.badTime", { time: formatHour(17) })}</p></Show>
      <p class={SUB}>{ns("dnd.sub")}</p>
    </section>
  );
}

/** The volume, and whether sounds wait for Papote not to be in front. */
function Sounds(props: { change: Change }) {
  return (
    <section class={CARD} id="notifications-sounds" aria-labelledby="nt-snd-h">
      <h2 id="nt-snd-h">{ns("sounds.title")}</h2>
      <div class={LINE}>
        <span id="nt-volume-l">{ns("sounds.volume")}</span>
        <span class={VOLUME}>
          <Glyph name="volume" />
          <Slider
            label={ns("sounds.volume")}
            data-setting="volume"
            value={notificationPrefs.volume}
            onChange={(v) => { props.change((p) => { p.volume = v; }); }}
          />
          <Glyph name="volume-2" />
          <output class={VOLUME_OUT} aria-live="off">{new Intl.NumberFormat(undefined, { style: "percent" }).format(notificationPrefs.volume / 100)}</output>
        </span>
      </div>
      <div class={SETROW}>
        <div class={NMAIN}>
          <b id="nt-away-l">{ns("sounds.away")}</b>
          <span class={NMETA} id="nt-away-hint">{ns("sounds.awayDetail")}</span>
        </div>
        <SwitchControl
          labelHidden
          label={ns("sounds.away")}
          aria-describedby="nt-away-hint"
          data-setting="soundOnlyAway"
          checked={notificationPrefs.soundOnlyAway}
          onChange={(on) => { props.change((p) => { p.soundOnlyAway = on; }); }}
        />
      </div>
      <p class={SUB}>{ns("sounds.sub")}</p>
    </section>
  );
}

/** Each workspace's level: Everything, Only when it needs me, Bell only. */
function WorkspaceLevels(props: { change: Change }) {
  const setMode = (slug: string, mode: WorkspaceMode) => {
    props.change((p) => {
      p.workspaces = withWorkspaceMode(p.workspaces, slug, mode, (s) => workspaces.list.some((w) => w.slug === s));
    });
  };
  return (
    <section class={CARD} id="notifications-workspaces" aria-labelledby="nt-ws-h">
      <div>
        <h2 id="nt-ws-h">{ns("ws.title")}</h2>
        <p class={SUB}>{ns("ws.sub")}</p>
      </div>
      <ul class={WS_LIST}>
        <For each={workspaces.list} fallback={<li class={WS_ITEM}><span class="text-muted">{ns("ws.none")}</span></li>}>
          {(w) => (
            <li class={WS_ITEM} data-workspace={w.slug}>
              <WorkspaceAvatar slug={w.slug} avatar={w.avatar} size={20} />
              <b>{w.name}</b>
              <Select
                aria-label={ns("ws.field", { workspace: w.name })}
                data-setting={`workspace.${w.slug}`}
                value={notificationPrefs.workspaces[w.slug] ?? "everything"}
                options={MODE_OPTIONS}
                onChange={(v) => { if (isMode(v)) setMode(w.slug, v); }}
              />
            </li>
          )}
        </For>
      </ul>
    </section>
  );
}

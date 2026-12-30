// Settings › Notifications › What reaches you: per kind of bell entry, a toast, a sound (which
// one, and ▶ to hear it) and a system notification (the column also decides what is pushed to a
// phone, state/pushPrefs.ts); then whether system notifications can be shown here, with the
// permission asked on a press (never on load), unless the part on this device says it.

import type { NotificationKind } from "@bindings/NotificationKind";
import { For, Match, Show, Switch } from "solid-js";
import { NOTIFICATION_KINDS } from "../../api/notificationWire";
import { desktopPermission, requestDesktopPermission } from "../../state/desktopNotify";
import { isTauri } from "../../state/external";
import { SOUND_NAMES, notificationPrefs, type KindPrefs, type SoundName } from "../../state/notificationPrefs";
import { KIND_ROWS, SOUND_LABELS, ns } from "../../state/notificationStrings";
import { sounds } from "../../state/sounds";
import { KindSign } from "../frame/BellEntry";
import { TOAST_FACE } from "../frame/bellLook";
import { Button, Glyph, IconButton, Select, SwitchControl, type Choice } from "../lib";
import { NMAIN, NMETA } from "../look";
import { CARD } from "./look";
import { NotificationColumnsHelp } from "./NotificationColumnsHelp";
import { devicePartShown } from "./NotificationDevice";
import { NK, NK_CELL, NK_FOOT, NK_HEAD, NK_KIND, NK_LABEL, NK_LABEL_SOUND, NK_ROW, NK_SOUND_SELECT, NK_TITLE, PERMISSION, SUB } from "./notificationsLook";

const SOUND_OPTIONS: Choice[] = SOUND_NAMES.map((s) => ({ value: s, label: SOUND_LABELS[s] }));

function isSound(value: string): value is SoundName {
  return (SOUND_NAMES as readonly string[]).includes(value);
}

export function NotificationKinds(props: { change: (fn: (p: typeof notificationPrefs) => void) => void }) {
  const set = (kind: NotificationKind, patch: Partial<KindPrefs>) => {
    props.change((p) => { Object.assign(p.kinds[kind], patch); });
  };
  const anyDesktop = () => NOTIFICATION_KINDS.some((k) => notificationPrefs.kinds[k].desktop);
  return (
    <section class={CARD} id="notifications-kinds" aria-labelledby="nt-kinds-h">
      <div>
        <div class={NK_TITLE}>
          <h2 id="nt-kinds-h">{ns("kinds.title")}</h2>
          <NotificationColumnsHelp />
        </div>
        <p class={SUB}>{ns("kinds.sub")}</p>
      </div>
      <fieldset class={`m-0 min-inline-0 border-0 p-0 ${NK}`} aria-labelledby="nt-kinds-h">
        <div class={NK_HEAD} aria-hidden="true">
          <span>{ns("kinds.event")}</span><span>{ns("kinds.toast")}</span><span>{ns("kinds.sound")}</span><span>{ns("kinds.desktop")}</span>
        </div>
        <For each={NOTIFICATION_KINDS}>
          {(kind) => {
            const row = KIND_ROWS[kind];
            const k = () => notificationPrefs.kinds[kind];
            return (
              <div class={NK_ROW} data-kind={kind}>
                <div class={NK_KIND}>
                  <span class={TOAST_FACE[kind]} aria-hidden="true"><KindSign kind={kind} /></span>
                  <div class={NMAIN}>
                    <b>{row.name}</b>
                    <span class={NMETA}>{row.detail}</span>
                  </div>
                </div>
                <div class={NK_CELL}>
                  <span class={NK_LABEL} aria-hidden="true">{ns("kinds.toast")}</span>
                  <SwitchControl labelHidden label={row.toast} data-setting={`${kind}.toast`} checked={k().toast} onChange={(on) => { set(kind, { toast: on }); }} />
                </div>
                <div class={NK_CELL}>
                  <span class={NK_LABEL_SOUND} aria-hidden="true">{ns("kinds.sound")}</span>
                  <SwitchControl labelHidden label={row.sound} data-setting={`${kind}.sound`} checked={k().sound} onChange={(on) => { set(kind, { sound: on }); }} />
                  <Select
                    class={NK_SOUND_SELECT}
                    aria-label={row.sound}
                    data-setting={`${kind}.soundName`}
                    data-off={k().sound ? undefined : ""}
                    value={k().soundName}
                    options={SOUND_OPTIONS}
                    onChange={(v) => { if (isSound(v)) set(kind, { soundName: v }); }}
                  />
                  <IconButton
                    icon="play"
                    size="small"
                    label={ns("kinds.play", { sound: SOUND_LABELS[k().soundName] })}
                    data-action="play-sound"
                    onPress={() => { sounds.preview(k().soundName, notificationPrefs.volume); }}
                  />
                </div>
                <div class={NK_CELL}>
                  <span class={NK_LABEL} aria-hidden="true">{ns("kinds.desktop")}</span>
                  <SwitchControl labelHidden label={row.desktop} data-setting={`${kind}.desktop`} checked={k().desktop} onChange={(on) => { set(kind, { desktop: on }); }} />
                </div>
              </div>
            );
          }}
        </For>
      </fieldset>
      {/* In a browser tab of a remote Papote, "Notifications on this device" says what reaches this
          device (NotificationDevice.tsx): the page's own permission line would say it twice. */}
      <Show when={anyDesktop() && !devicePartShown()}>
        <DesktopPermission />
      </Show>
      <div class={NK_FOOT}>
        <Glyph name="bell" />
        <span>{ns("kinds.foot")}</span>
      </div>
    </section>
  );
}

/** Whether desktop notifications can be shown here, and Allow while the browser has not been asked. */
function DesktopPermission() {
  return (
    <output class={PERMISSION} data-desktop-permission={desktopPermission()}>
      <Switch>
        <Match when={desktopPermission() === "default"}>
          <span>{ns("desk.default")}</span>
          <Button tone="primary" data-action="allow-desktop" onPress={() => void requestDesktopPermission()}>{ns("desk.allow")}</Button>
        </Match>
        {/* In a browser, the page's own notifications show only while its tab stays open. */}
        <Match when={desktopPermission() === "granted"}><span>{isTauri() ? ns("desk.granted") : ns("desk.grantedTab")}</span></Match>
        <Match when={desktopPermission() === "denied"}><span>{ns("desk.denied")}</span></Match>
        <Match when={desktopPermission() === "unsupported"}><span>{ns("desk.unsupported")}</span></Match>
        <Match when={desktopPermission() === "app-missing"}><span>{ns("desk.appMissing")}</span></Match>
        <Match when={desktopPermission() === "checking"}><span>{ns("desk.checking")}</span></Match>
      </Switch>
    </output>
  );
}

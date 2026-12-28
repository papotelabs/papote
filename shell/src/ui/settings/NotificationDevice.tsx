// Settings › Notifications › Notifications on this device: Web Push, shown only in a browser tab of
// a remote Papote (state/pushLive.ts). Whether this device can be alerted with Papote closed or the
// screen locked, and why not with what to do; Turn on (the browser's permission is asked only by
// that press), Send a test with its outcome in words, Turn off; and what the push service sees.

import { Match, Show, Switch } from "solid-js";
import { ns } from "../../state/notificationStrings";
import type { PushView } from "../../state/push";
import { pushApplies, pushDevice } from "../../state/pushLive";
import { noteWords, whyWords } from "../../state/pushWords";
import { Button, Glyph } from "../lib";
import { FORM_ERROR } from "../look";
import { CARD, NOTE_LINE } from "./look";
import { DEVICE_ACTIONS, DEVICE_NOTE, PERMISSION, SUB } from "./notificationsLook";

/** Whether the part is on the page: a browser tab of a remote Papote, whose server is one. */
export function devicePartShown(): boolean {
  return pushApplies() && pushDevice.view().kind !== "absent";
}

export function NotificationDevice() {
  const d = pushDevice;
  const view = () => d.view();
  const errorOf = (v: PushView) => (v.kind === "error" ? v.message : null);
  const whyOf = (v: PushView) => (v.kind === "blocked" ? v.why : null);
  const onOrOff = () => view().kind === "on" || view().kind === "off";
  return (
    <Show when={devicePartShown()}>
      <section class={CARD} id="notifications-device" aria-labelledby="nt-device-h" data-push={view().kind}>
        <div>
          <h2 id="nt-device-h">{ns("device.title")}</h2>
          <p class={SUB}>{ns("device.sub")}</p>
        </div>
        <Switch>
          <Match when={view().kind === "checking"}>
            <p class={PERMISSION} role="status">{ns("device.checking")}</p>
          </Match>
          <Match when={errorOf(view())}>
            {(message) => (
              <div class={DEVICE_ACTIONS}>
                <p class={FORM_ERROR} role="alert">{ns("device.statusError", { error: message() })}</p>
                <Button data-action="push-retry" onPress={() => void d.check()}>{ns("device.retry")}</Button>
              </div>
            )}
          </Match>
          <Match when={whyOf(view())}>
            {(why) => <p class={PERMISSION} data-push-why={why()}>{whyWords(why())}</p>}
          </Match>
          <Match when={onOrOff()}>
            <p class={PERMISSION} data-push-state={view().kind}>
              <Glyph name="bell" />
              <span>{view().kind === "on" ? ns("device.on") : ns("device.off")}</span>
            </p>
            <div class={DEVICE_ACTIONS}>
              <Show
                when={view().kind === "on"}
                fallback={
                  <Button tone="primary" data-action="push-on" disabled={d.busy() !== null} onPress={() => void d.turnOn()}>
                    {d.busy() === "on" ? ns("device.turningOn") : ns("device.turnOn")}
                  </Button>
                }
              >
                <Button data-action="push-test" disabled={d.busy() !== null} onPress={() => void d.test()}>
                  {d.busy() === "test" ? ns("device.testing") : ns("device.test")}
                </Button>
                <Button data-action="push-off" disabled={d.busy() !== null} onPress={() => void d.turnOff()}>
                  {d.busy() === "off" ? ns("device.turningOff") : ns("device.turnOff")}
                </Button>
              </Show>
            </div>
          </Match>
        </Switch>
        <Show when={d.note()}>
          {(note) => {
            const words = () => noteWords(note());
            return (
              <p class={DEVICE_NOTE} role={words().bad ? "alert" : "status"} data-push-note={note().kind} data-bad={words().bad ? "" : undefined}>
                {words().text}
              </p>
            );
          }}
        </Show>
        <div class={NOTE_LINE}>
          <Glyph name="lock" />
          <span>{ns("device.privacy")}</span>
        </div>
      </section>
    </Show>
  );
}

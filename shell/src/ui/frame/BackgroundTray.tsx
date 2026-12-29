// The background tray, at the right end of the status bar: an icon that tells of the work
// Papote and the plugins do that no screen shows (a plugin compiled, a repository cloned, an update
// downloading). A greyed check in a circle while nothing runs (no spinner: nothing loads); a
// spinner in the accent, turning, while something
// does, with what runs beside it (the icon alone in a narrow window). A press (Enter, Space) opens
// a popover above it listing each activity: its label and detail, who runs it, for how long, what
// is left when it gave an estimate, and a bar when it says how far it is. Escape or a press
// outside closes it and gives focus back to the icon.
//
// Its name says how many run; a change of that count is read aloud once it has settled
// (state/background.ts). An activity shows only 400 ms after it began.
//
// No slot and no menu of its own: a plugin adds to the tray by declaring an activity (its backend's
// `background.*` notifications, a view's `beginBackground`), and the tray only shows.

import type { BackgroundActivity } from "@bindings/BackgroundActivity";
import { For, Show, createEffect, createMemo, createSignal, onCleanup } from "solid-js";
import { createAnnouncement, depsOf, metaAround, percentOf, sourceName, trayLabel, trayText, type TrayDeps } from "../../state/background";
import { bg, bgCount } from "../../state/backgroundStrings";
import { Button, Popover, Progress } from "../lib";
import * as L from "./backgroundLook";

/** The popover's id, which the button controls. */
export const TRAY_POP_ID = "background-pop";

const sameIds = (a: readonly string[], b: readonly string[]) => a.length === b.length && a.every((id, i) => id === b[i]);

export interface BackgroundTrayProps {
  /** The activities to show, in the order they began. */
  activities: readonly BackgroundActivity[];
  /** A plugin's name by its id; undefined when the workspace does not know it. */
  pluginName: (id: string) => string | undefined;
  /** Why the activities are not known (not connected, the list failed), said in the popover; else null. */
  problem?: string | null;
  /** The clock and the timers (the rows' times, the count's announcement), for tests. */
  deps?: TrayDeps;
}

export function BackgroundTray(props: BackgroundTrayProps) {
  // eslint-disable-next-line solid/reactivity -- the clock and the timers are given once, with the component
  const deps = depsOf(props.deps);
  const [anchor, setAnchor] = createSignal<HTMLButtonElement>();
  const [open, setOpen] = createSignal(false);
  const [now, setNow] = createSignal(deps.now());
  const count = () => props.activities.length;
  // Rows are kept by id: an activity that changes (its progress) is the same row, redrawn in place.
  const ids = createMemo(() => props.activities.map((a) => a.id), [], { equals: sameIds });
  const byId = (id: string) => props.activities.find((a) => a.id === id);
  const said = createAnnouncement(count, deps);
  // The rows' clock ticks, each second, only while the popover shows them.
  createEffect(() => {
    if (!open()) return;
    let timer: unknown = null;
    const tick = () => {
      setNow(deps.now());
      timer = deps.setTimer(tick, 1000);
    };
    tick();
    onCleanup(() => { deps.clearTimer(timer); });
  });
  return (
    <>
      <Button
        ref={setAnchor}
        emphasis="low"
        icon={count() > 0 ? "loader" : "circle-check"}
        class={L.TRAY_ITEM}
        label={trayLabel(props.activities)}
        aria-controls={open() ? TRAY_POP_ID : undefined}
        data-status="background"
        data-action="open-background"
        data-from={count() === 0 ? bg("tray.from.idle") : bgCount("tray.from.running", count())}
        data-running={count() > 0 ? "" : undefined}
        onPress={() => setOpen(!open())}
      >
        <Show when={trayText(props.activities)}>
          {(text) => <span class={L.TRAY_TEXT} data-part="background-text">{text()}</span>}
        </Show>
      </Button>
      <span class="sr-only" role="status" data-part="background-live">{said()}</span>
      <Popover
        open={open()}
        anchor={anchor()}
        label={bg("pop.title")}
        placement="top-end"
        width={20}
        compactWidth="fill"
        id={TRAY_POP_ID}
        onClose={() => setOpen(false)}
      >
        <div class={L.POP}>
          <h3 class={L.POP_TITLE}>{bg("pop.title")}</h3>
          <Show when={props.problem} fallback={
            <Show when={count() > 0} fallback={<p class={L.POP_NOTE} data-part="background-empty">{bg("pop.empty")}</p>}>
              <ul class={L.POP_LIST}>
                <For each={ids()}>
                  {(id) => (
                    <Show when={byId(id)}>
                      {(activity) => <Row activity={activity()} source={sourceName(activity().source, props.pluginName)} now={now()} />}
                    </Show>
                  )}
                </For>
              </ul>
            </Show>
          }>
            {(problem) => <p class={L.POP_NOTE} data-part="background-problem">{problem()}</p>}
          </Show>
        </div>
      </Popover>
    </>
  );
}

/** One activity in the popover. */
function Row(props: { activity: BackgroundActivity; source: string; now: number }) {
  const percent = () => percentOf(props.activity);
  const meta = () => metaAround(props.activity, props.now);
  return (
    <li class={L.ROW} data-activity={props.activity.id} data-source={props.activity.source.kind}>
      <span class={L.ROW_LABEL}>{props.activity.label}</span>
      <Show when={props.activity.detail}>{(detail) => <span class={L.ROW_DETAIL}>{detail()}</span>}</Show>
      <span class={L.ROW_META}>
        {meta()[0]}<span class={L.ROW_SOURCE[props.activity.source.kind]}>{props.source}</span>{meta()[1]}
      </span>
      {/* A test, not the value: 0% draws its bar too. */}
      <Show when={percent() !== null}>
        <Progress
          class={L.ROW_BAR}
          label={bg("row.progress", { label: props.activity.label })}
          progress={{ value: percent() ?? 0, max: 100 }}
          valueText={bg("row.percent", { percent: percent() ?? 0 })}
        />
      </Show>
    </li>
  );
}

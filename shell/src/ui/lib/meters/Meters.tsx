// The library's meters and status family: `ui-meter`, `ui-gauge`, `ui-status-dot`, `ui-status` and
// `ui-time` of the plugin contract (packages/plugin/src/meter.ts), for plugin views and the shell
// alike. None sends anything: each is drawn from its props, and `Time` keeps itself right.

import { Show, children, createEffect, createSignal, on, onCleanup, type JSX } from "solid-js";
import { STATE_ICON, STATE_TONE, type StatusState, type Tone } from "@papote/plugin";
import { Badge } from "../layout";
import { Progress } from "../display";
import { cx, toneAttr } from "../native";
import { DOT, DOT_FILL, DOT_PULSE, GAUGE, GAUGE_SIZE, GAUGE_STROKE, METER, STATUS_DETAIL, TIME } from "./meterLook";
import { STATE_WORD } from "./meterStrings";
import { fractionOf, type BarModel } from "./meterModel";
import { atNextMinute } from "./minuteClock";
import { MAX_DELAY, fullTime, nextTickMs, timeText, type TimeSpec } from "./timeModel";

/** A bar with its label and its reading drawn above it. */
export function Meter(props: { label: string; bar: BarModel; tone?: Tone; text?: string; size?: "small" | "regular" }) {
  return (
    <div class={cx(METER.root, props.size === "small" && METER.small)}>
      <div class={METER.head}>
        <span class={METER.label}>{props.label}</span>
        <Show when={props.text}>{(text) => <span class={METER.text}>{text()}</span>}</Show>
      </div>
      <Progress label={props.label} progress={props.bar.progress} segments={props.bar.segments} mark={props.bar.mark} tone={props.tone} valueText={props.text} />
    </div>
  );
}

/** The ring's radius for a circumference of 100, so a dash length is a percentage. */
const RADIUS = 15.9155;

/** A radial gauge: a ring filled by the bar's fraction, a tick at its threshold, its reading in the middle. */
export function Gauge(props: { label: string; bar: BarModel; tone?: Tone; text?: string; showLabel?: boolean; size?: "small" | "regular" | "large" }) {
  const size = () => GAUGE_SIZE[props.size ?? "regular"];
  const filled = () => Math.round(fractionOf(props.bar) * 10000) / 100;
  const tick = () => {
    const mark = props.bar.mark;
    if (mark === null) return null;
    const angle = (mark / 100) * 2 * Math.PI;
    const at = (r: number) => ({ x: 18 + r * Math.cos(angle), y: 18 + r * Math.sin(angle) });
    return { from: at(RADIUS - 3), to: at(RADIUS + 2) };
  };
  return (
    <div class={GAUGE.root}>
      <div
        class={cx(GAUGE.ring, size().box)}
        aria-hidden="true"
      >
        <svg class={GAUGE.svg} viewBox="0 0 36 36" aria-hidden="true">
          <circle class={GAUGE.track} cx="18" cy="18" r={RADIUS} stroke-width="3.5" />
          <Show when={props.bar.progress}>
            <circle class={cx("fill-none", GAUGE_STROKE[toneAttr(props.tone)])} cx="18" cy="18" r={RADIUS} stroke-width="3.5" stroke-dasharray={`${String(filled())} 100`} />
          </Show>
          <Show when={tick()}>{(t) => <line class={GAUGE.mark} x1={t().from.x} y1={t().from.y} x2={t().to.x} y2={t().to.y} stroke-width="1.2" />}</Show>
        </svg>
        <Show when={props.text}>{(text) => <span class={cx(GAUGE.text, size().text)} aria-hidden="true">{text()}</span>}</Show>
      </div>
      {/* The reading for assistive technology: a native <meter>, since the ring is drawn art. */}
      <Show when={props.bar.progress} fallback={<span class="sr-only">{props.label}{props.text ? `: ${props.text}` : ""}</span>}>
        {(p) => <meter class="sr-only" min={0} max={p().max} value={p().value} aria-label={props.label} aria-valuetext={props.text} />}
      </Show>
      <Show when={props.showLabel}><span class={GAUGE.label}>{props.label}</span></Show>
    </div>
  );
}

/** The state's words when a view gave none. */
const wordOf = (state: StatusState | null): string => (state ? STATE_WORD[state] : "");

/** A dot in the colour of a state (or a tone); `label` names it, since colour is never alone. */
export function StatusDot(props: { label: string; state: StatusState | null; tone?: Tone }) {
  const tone = (): Tone => (props.state ? STATE_TONE[props.state] : toneAttr(props.tone));
  const pulses = () => props.state === "running" || props.state === "stopping";
  const name = () => props.label || wordOf(props.state);
  return (
    <span class={cx(DOT, DOT_FILL[tone()], pulses() && DOT_PULSE)} title={name()} data-tone={tone()} data-state={props.state ?? undefined}>
      <span class="sr-only">{name()}</span>
    </span>
  );
}

/** A badge for a state: its tone and icon from the shared vocabulary, its words from the view or the shell. */
export function Status(props: { state: StatusState; detail?: string; icon?: string; children?: JSX.Element }): JSX.Element {
  const words = children(() => props.children);
  const has = () => { const w = words(); return Array.isArray(w) ? w.length > 0 : w !== undefined && w !== null && w !== ""; };
  return (
    <Badge icon={props.icon || STATE_ICON[props.state]} tone={STATE_TONE[props.state]}>
      <span data-state={props.state}><Show when={has()} fallback={wordOf(props.state)}>{words()}</Show></span>
      <Show when={props.detail}>{(detail) => <span class={STATUS_DETAIL}> {detail()}</span>}</Show>
    </Badge>
  );
}

/**
 * A time that keeps itself right: relative, a duration or a countdown, redrawn by its own timer
 * when its text may change (never more often than needed), so a view sends the moment once.
 */
export function Time(props: { spec: TimeSpec; locale?: string; now?: () => number }) {
  const clock = () => (props.now ?? Date.now)();
  const [now, setNow] = createSignal(clock());
  createEffect(() => {
    // Reading `now` makes each tick reschedule the next; reading `spec` restarts it when the node changes.
    const delay = nextTickMs(props.spec, now());
    if (delay === null) return;
    // Nothing to change within a minute: the shared clock checks it again (minuteClock.ts).
    if (delay >= MAX_DELAY) {
      onCleanup(atNextMinute(() => { setNow(clock()); }));
      return;
    }
    const id = setTimeout(() => { setNow(clock()); }, delay);
    onCleanup(() => { clearTimeout(id); });
  });
  // A changed moment is read at once, not at the next tick.
  createEffect(on(() => props.spec, () => { setNow(clock()); }, { defer: true }));
  const text = () => timeText(props.spec, now(), props.locale);
  return (
    <time class={TIME} dateTime={props.spec.mode === "duration" ? undefined : new Date(props.spec.at).toISOString()} title={fullTime(props.spec.at, props.locale)}>
      {text()}
    </time>
  );
}

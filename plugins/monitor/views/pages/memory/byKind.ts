// "Memory by kind" (mockup monitor-plugin#memory, the first card): the processes' RSS over the
// range stacked by kind, the peak marked and named, a time axis, and a legend of chips whose
// press hides a kind. Built once, updated in place.
//
// The scale is Fit (to the peak) or To the alert (reaching the memory alert's bar, `alerts`'s
// `settings.memory.bytes`); the bar is a dashed line whenever it is within the scale, and the note
// under the legend says when Fit leaves it above. The switch is off while the alert is off or its
// bar is not known yet. The chart (`ui-chart`) draws no y axis: the scale is said in words above
// it. The legend lists the kinds top to bottom; the chart's tooltip names each kind in its colour.
// A kind unticked in Settings (`kinds`) is left out of the stack, as out of the totals, and its
// chip is greyed and cannot be pressed.

import { el, type MutationRecord } from "@papote/plugin/view";
import type { Kind } from "../../shared/answers.ts";
import { LiveChart } from "../../shared/chart.ts";
import { LiveProp, LiveText, type Drawn } from "../../shared/live.ts";
import type { PageEnv } from "../../shared/page.ts";
import { KIND_COLOR } from "../../shared/palette.ts";
import { span } from "../../shared/series.ts";
import { STACK_ORDER, chartScale, stackKinds, stackPeak, ticks, uncountedKinds } from "./model.ts";
import type { MemoryWords } from "./strings.ts";

const CHART_HEIGHT = 300;
const TICKS = 5;
/** The legend's order: the stack's, top to bottom, as the mockup lists them. */
const LEGEND_ORDER: readonly Kind[] = [...STACK_ORDER].reverse();

export interface ByKindActions {
  /** The kinds the person hid; the card toggles them and asks for a redraw. */
  readonly hidden: Set<Kind>;
  /** The scale the person chose: to the peak, or to the alert's bar. */
  readonly scale: { toAlert: boolean };
  redraw(): void;
}

export function byKindCard(w: MemoryWords, actions: ByKindActions): Drawn<PageEnv> {
  const peakText = new LiveText("");
  const scale = new LiveText("");
  const chart = new LiveChart({ kind: "area", label: "", time: true, format: "bytes", peak: true, height: CHART_HEIGHT, series: [], x: [] });
  const axis = Array.from({ length: TICKS }, () => new LiveText(""));
  const note = new LiveText("");
  const alertNote = new LiveText("");
  const switcher = el("ui-segmented", { label: w.t("scaleSwitch"), value: "fit", options: [{ value: "fit", label: w.t("fit") }, { value: "alert", label: w.t("toAlert") }] }, [], {
    change: ({ value }) => {
      actions.scale.toAlert = value === "alert";
      actions.redraw();
    },
  });
  const switchValue = new LiveProp(switcher, "value");
  const switchOff = new LiveProp(switcher, "disabled");
  const chips = LEGEND_ORDER.map((kind) => {
    const total = new LiveText("");
    const node = el("ui-chip", { label: w.t(`kind.${kind}`), selected: true }, [el("ui-text", { size: "small", emphasis: "high" }, [total.node])], {
      press: () => {
        if (actions.hidden.has(kind)) actions.hidden.delete(kind);
        else actions.hidden.add(kind);
        actions.redraw();
      },
    });
    const tip = el("ui-tooltip", { for: node.id, text: "" });
    return { kind, node, tip, total, selected: new LiveProp(node, "selected"), disabled: new LiveProp(node, "disabled"), tipText: new LiveProp(tip, "text") };
  });
  const node = el("ui-card", { title: w.t("byKind"), subtitle: "" }, [
    el("ui-card-actions", {}, [switcher]),
    el("ui-row", { gap: 2, align: "center", wrap: true }, [
      el("ui-text", { size: "small", emphasis: "high" }, [peakText.node]),
      el("ui-text", { size: "small", emphasis: "low" }, [scale.node]),
    ]),
    chart.node,
    el("ui-row", { gap: 2, justify: "between" }, axis.map((t) => el("ui-text", { size: "small", emphasis: "low" }, [t.node]))),
    el("ui-row", { gap: 2, align: "center", wrap: true }, chips.flatMap((c) => [c.node, c.tip])),
    el("ui-text", { size: "small", emphasis: "low" }, [note.node]),
    el("ui-text", { size: "small", emphasis: "low" }, [alertNote.node]),
  ]);
  const sub = new LiveProp(node, "subtitle");

  const update = (e: PageEnv): MutationRecord[] => {
    const f = e.formats;
    const range = e.words.t(`range.${e.state.range}`);
    const uncounted = uncountedKinds(e.state.processes);
    const left = new Set<Kind>([...actions.hidden, ...uncounted]);
    const stack = stackKinds(e.state.history, left);
    // Every counted kind shown: the total's own peak, as the Overview's tile gives it.
    const allCounted = [...actions.hidden].every((k) => uncounted.has(k));
    const peak = stackPeak(stack, allCounted ? (e.state.history?.total ?? null) : null);
    const { from, to } = span(e.state, e.now);
    const memory = e.state.alerts?.settings.memory;
    const bar = memory?.on && memory.bytes !== null ? memory.bytes : null;
    const toAlert = actions.scale.toAlert && bar !== null;
    const { max, threshold } = chartScale(peak?.value ?? 0, bar, toAlert);
    const total = e.state.processes?.machine.memoryBytes ?? 0;
    const byKind = e.state.processes?.totals.byKind ?? {};
    const now = stack.totals.at(-1);
    const allHidden = LEGEND_ORDER.every((k) => left.has(k));
    return [
      ...sub.set(w.t("byKindSub", { range })),
      ...peakText.set(peak ? w.t("peak", { value: f.bytes(peak.value), time: f.time(peak.time) }) : ""),
      ...scale.set(peak ? w.t("scale", { max: f.bytes(max) }) : ""),
      ...chart.set({
        series: stack.series.map((s) => ({ name: w.t(`kind.${s.kind}`), color: KIND_COLOR[s.kind], values: s.values })),
        x: stack.times, from, to, max, threshold,
        label: peak && now !== undefined
          ? w.t("chart", { range, now: f.bytes(now), peak: f.bytes(peak.value), time: f.time(peak.time) })
          : w.t("chartEmpty", { range }),
      }),
      ...switchValue.set(toAlert ? "alert" : "fit"),
      ...switchOff.set(bar === null),
      ...alertNote.set(alertNoteText(w, e, { memory, bar, max, total })),
      ...ticks(from, to, TICKS).flatMap((t, i) => axis[i]?.set(f.time(t)) ?? []),
      ...chips.flatMap((c) => {
        const usage = byKind[c.kind];
        const size = usage && usage.processes > 0 ? f.bytes(usage.rssBytes) : w.t("none");
        const off = uncounted.has(c.kind);
        return [
          ...c.total.set(size),
          ...c.selected.set(!left.has(c.kind)),
          ...c.disabled.set(off),
          ...c.tipText.set(w.t(off ? "legendNotCounted" : "legendTip", { kind: w.t(`kind.${c.kind}`), size })),
        ];
      }),
      ...note.set(noteText(w, allHidden, stack.times.length === 0)),
    ];
  };
  return { node, update };
}

type MemorySettings = NonNullable<PageEnv["state"]["alerts"]>["settings"]["memory"];

/** The line under the legend about the memory alert's bar against the chart's top. */
function alertNoteText(w: MemoryWords, e: PageEnv, a: { memory: MemorySettings | undefined; bar: number | null; max: number; total: number }): string {
  const { memory, bar, max, total } = a;
  if (bar === null || memory === undefined) return memory && !memory.on ? w.t("alertOff") : "";
  const f = e.formats;
  return w.t(bar > max ? "alertAbove" : "alertAt", { bar: f.bytes(bar), percent: f.percent(memory.percent), total: total > 0 ? f.bytes(total) : "…" });
}

function noteText(w: MemoryWords, allHidden: boolean, noHistory: boolean): string {
  if (allHidden) return w.t("allHidden");
  return noHistory ? w.t("noHistory") : "";
}

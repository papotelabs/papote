// "Memory by kind" (mockup monitor-plugin#memory, the first card): the processes' RSS over the
// range stacked by kind, the peak marked and named, a time axis, and a legend of chips whose
// press hides a kind. Built once, updated in place.
//
// The scale is Fit (to the peak) or To the alert (reaching the memory alert's bar, `alerts`'s
// `settings.memory.bytes`); the bar is a dashed line whenever it is within the scale, and the note
// under the legend says when Fit leaves it above. The switch is off while the alert is off or its
// bar is not known yet. The y-axis labels and grid lines are left out too: a
// chart's markup holds no text (shared/chart.ts), so the scale is said in words above it. The
// legend's colour squares are left out: a `ui-svg` is drawn in a framed box at least 48 px tall,
// and no component draws a small patch of colour; the legend lists the kinds top to bottom.

import { el, type MutationRecord } from "@papote/plugin/view";
import type { Kind } from "../../shared/answers.ts";
import { CHART_WIDTH, areaChart } from "../../shared/chart.ts";
import { LiveProp, LiveText, type Drawn } from "../../shared/live.ts";
import type { PageEnv } from "../../shared/page.ts";
import { KIND_COLOR } from "../../shared/palette.ts";
import { span } from "../../shared/series.ts";
import { STACK_ORDER, byteMax, chartScale, stackKinds, stackPeak, ticks } from "./model.ts";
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
  const sub = new LiveText("");
  const peakText = new LiveText("");
  const scale = new LiveText("");
  const chart = el("ui-svg", { svg: "", label: "", zoom: false });
  const svg = new LiveProp(chart, "svg");
  const chartLabel = new LiveProp(chart, "label");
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
    return { kind, node, tip, total, selected: new LiveProp(node, "selected"), tipText: new LiveProp(tip, "text") };
  });
  const node = el("ui-panel", { label: w.t("byKind") }, [
    el("ui-stack", { gap: 2, pad: 3 }, [
      el("ui-row", { gap: 2, align: "center", justify: "between", wrap: true }, [
        el("ui-row", { gap: 2, align: "center", wrap: true }, [
          el("ui-heading", { level: 2, size: "small" }, [w.t("byKind")]),
          el("ui-text", { size: "small", emphasis: "low" }, [sub.node]),
        ]),
        el("ui-row", { gap: 2, align: "center", wrap: true }, [
          el("ui-text", { size: "small", emphasis: "high" }, [peakText.node]),
          el("ui-text", { size: "small", emphasis: "low" }, [scale.node]),
          switcher,
        ]),
      ]),
      chart,
      el("ui-row", { gap: 2, justify: "between" }, axis.map((t) => el("ui-text", { size: "small", emphasis: "low" }, [t.node]))),
      el("ui-row", { gap: 2, align: "center", wrap: true }, chips.flatMap((c) => [c.node, c.tip])),
      el("ui-text", { size: "small", emphasis: "low" }, [note.node]),
      el("ui-text", { size: "small", emphasis: "low" }, [alertNote.node]),
    ]),
  ]);

  const update = (e: PageEnv): MutationRecord[] => {
    const f = e.formats;
    const range = e.words.t(`range.${e.state.range}`);
    const stack = stackKinds(e.state.history, actions.hidden);
    const peak = stackPeak(stack);
    const { from, to } = span(e.state, e.now);
    const memory = e.state.alerts?.settings.memory;
    const bar = memory?.on && memory.bytes !== null ? memory.bytes : null;
    const toAlert = actions.scale.toAlert && bar !== null;
    const { max, threshold } = chartScale(peak?.value ?? 0, bar, toAlert);
    const total = e.state.processes?.machine.memoryBytes ?? 0;
    const byKind = e.state.processes?.totals.byKind ?? {};
    const now = stack.totals.at(-1);
    const allHidden = actions.hidden.size === LEGEND_ORDER.length;
    return [
      ...sub.set(w.t("byKindSub", { range })),
      ...peakText.set(peak ? w.t("peak", { value: f.bytes(peak.value), time: f.time(peak.time) }) : ""),
      ...scale.set(peak ? w.t("scale", { max: f.bytes(max) }) : ""),
      ...svg.set(areaChart({
        width: CHART_WIDTH, height: CHART_HEIGHT, times: stack.times, from, to, max,
        series: stack.series.map((s) => ({ color: KIND_COLOR[s.kind], values: s.values })),
        ...(peak ? { peak } : {}),
        ...(threshold !== null ? { threshold } : {}),
      })),
      ...switchValue.set(toAlert ? "alert" : "fit"),
      ...switchOff.set(bar === null),
      ...alertNote.set(bar === null || memory === undefined ? (memory && !memory.on ? w.t("alertOff") : "")
        : w.t(bar > max ? "alertAbove" : "alertAt", { bar: f.bytes(bar), percent: f.percent(memory.percent), total: total > 0 ? f.bytes(total) : "…" })),
      ...chartLabel.set(peak && now !== undefined
        ? w.t("chart", { range, now: f.bytes(now), peak: f.bytes(peak.value), time: f.time(peak.time) })
        : w.t("chartEmpty", { range })),
      ...ticks(from, to, TICKS).flatMap((t, i) => axis[i]?.set(f.time(t)) ?? []),
      ...chips.flatMap((c) => {
        const usage = byKind[c.kind];
        const size = usage && usage.processes > 0 ? f.bytes(usage.rssBytes) : w.t("none");
        return [
          ...c.total.set(size),
          ...c.selected.set(!actions.hidden.has(c.kind)),
          ...c.tipText.set(w.t("legendTip", { kind: w.t(`kind.${c.kind}`), size })),
        ];
      }),
      ...note.set(allHidden ? w.t("allHidden") : stack.times.length === 0 ? w.t("noHistory") : ""),
    ];
  };
  return { node, update };
}

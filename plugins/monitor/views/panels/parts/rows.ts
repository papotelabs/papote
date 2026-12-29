// The metric rows the Dashboard panels share (mockup monitor-plugin#dashboard): CPU and memory (the
// total now and a sparkline) and disk (the drive's free space and a bar). Each row's name is a link
// to its Monitor page, or to the culprit of the alert that holds on it, which draws it in the
// warning tone. The health panel stacks them; the cpu, memory and disk panels show one each.

import { el, type ChartColor, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import { CPU, PEAK_CPU, PEAK_RSS, RSS, type Alerts, type Processes } from "../../shared/answers.ts";
import { LiveChart, niceMax } from "../../shared/chart.ts";
import type { Formats } from "../../shared/format.ts";
import { LiveProp, LiveText, type Drawn } from "../../shared/live.ts";
import { CPU_COLOR, MEMORY_COLOR } from "../../shared/palette.ts";
import { gapped, span, stats } from "../../shared/series.ts";
import { isWide, rowAlert, rowHref, topConsumer, type RowId } from "../health/model.ts";
import type { HealthWords } from "../health/strings.ts";
import type { PanelEnv } from "./env.ts";

/** The sparklines' height in pixels; they take the panel's width. */
const SPARK_HEIGHT = 32;
/** A row over its alert is drawn in the warning tone. */
const WARN_COLOR = "warning";

type Usage = "cpu" | "memory";

/** A row's frame: its name as a link, its figure and the line under it, `graphic` below, the top consumer when wide. */
function frame(env: PanelEnv, id: RowId, graphic: ElementNode) {
  const href = rowHref(id, env.state.alerts);
  const link = el("ui-link", { href }, [env.words.t(id)]);
  const figure = new LiveText("");
  // One line: a figure never wraps from its unit (the row wraps around it instead).
  const figureText = el("ui-text", { emphasis: "high", truncate: true }, [figure.node]);
  const sub = new LiveText("");
  const top = new LiveText("");
  const lines: ElementNode[] = [
    el("ui-row", { gap: 2, align: "center", justify: "between", wrap: true }, [
      el("ui-text", { size: "small", emphasis: "high" }, [link]),
      el("ui-row", { gap: 1, align: "center", wrap: true }, [figureText, el("ui-text", { size: "small", emphasis: "low" }, [sub.node])]),
    ]),
    graphic,
  ];
  const wide = isWide(env.columns);
  if (wide) lines.push(el("ui-text", { size: "small", emphasis: "low" }, [top.node]));
  return {
    node: el("ui-stack", { gap: 0 }, lines),
    figure,
    sub,
    /** The top consumer's line: only in a wide panel, whose tree holds it. */
    setTop: (value: string): MutationRecord[] => (wide ? top.set(value) : []),
    href: new LiveProp(link, "href"),
    linkTone: new LiveProp(link, "tone"),
    figureTone: new LiveProp(figureText, "tone"),
  };
}

/** A sparkline (`ui-chart`), empty until its first update; its tooltip is off, a panel is a glance. */
function spark(format: "percent" | "bytes"): LiveChart {
  return new LiveChart({ kind: "sparkline", label: "", time: true, format, height: SPARK_HEIGHT, series: [], x: [] });
}

const rangeWord = (env: PanelEnv) => env.shared.t(`range.${env.state.range}`);

/** The alert's bar drawn on a row's sparkline, when it has one there. */
function thresholdOf(id: Usage, alertId: string, settings: Alerts["settings"] | undefined): number | undefined {
  if (id === "cpu") return settings?.cpu.percent;
  return alertId === "process" ? undefined : settings?.memory.bytes ?? undefined;
}

function usageFigure(p: Processes, id: Usage, f: Formats): string {
  return id === "cpu" ? f.percent(p.totals.cpuPercent) : f.bytes(p.totals.rssBytes);
}

function usageSub(p: Processes, id: Usage, f: Formats, w: HealthWords): string {
  if (id === "cpu") return p.machine.cpus > 0 ? w.plural("cores", p.machine.cpus) : "";
  const total = p.machine.memoryBytes;
  return total > 0 ? w.t("memorySub", { share: f.percent((p.totals.rssBytes / total) * 100), total: f.bytes(total) }) : "";
}

function usageColor(id: Usage): ChartColor {
  return id === "cpu" ? CPU_COLOR : MEMORY_COLOR;
}

/** The CPU or memory row: the total now and its sparkline, amber with its bar while its alert holds. */
export function usageRow(env0: PanelEnv, id: Usage): Drawn<PanelEnv> {
  const chart = spark(id === "cpu" ? "percent" : "bytes");
  const f0 = frame(env0, id, chart.node);
  const update = (env: PanelEnv): MutationRecord[] => {
    const { formats: f, words: w, state } = env;
    // Before the first sample the totals are zeros, not a reading.
    const p = state.processes?.sampledAt != null ? state.processes : null;
    const alert = rowAlert(state.alerts, id);
    const points = state.history?.total ?? [];
    const col = id === "cpu" ? CPU : RSS;
    const s = stats(points, col, id === "cpu" ? PEAK_CPU : PEAK_RSS);
    const threshold = alert ? thresholdOf(id, alert.id, state.alerts?.settings) : undefined;
    const now = id === "cpu" ? p?.totals.cpuPercent : p?.totals.rssBytes;
    const top = Math.max(s.peak?.value ?? 0, now ?? 0, threshold ?? 0);
    const { from, to } = span(env.state, env.now);
    const line = gapped(points, col);
    const consumer = topConsumer(p, id);
    const tone = alert ? "warning" : null;
    return [
      ...f0.figure.set(p ? usageFigure(p, id, f) : w.t("waiting")),
      ...f0.sub.set(p ? usageSub(p, id, f, w) : ""),
      ...f0.setTop(consumer ? w.t("top", { name: consumer.name }) : ""),
      ...f0.href.set(rowHref(id, state.alerts)),
      ...f0.linkTone.set(tone),
      ...f0.figureTone.set(tone),
      ...chart.set({
        series: [{ color: alert ? WARN_COLOR : usageColor(id), values: line.values }],
        x: line.x, from, to,
        max: niceMax(Math.max(id === "cpu" ? 10 : 1, top * 1.1)),
        threshold: threshold ?? null,
        label: w.t(id === "cpu" ? "cpuChart" : "memoryChart", { range: rangeWord(env) }),
      }),
    ];
  };
  return { node: f0.node, update };
}

/** The disk row: the drive's free space, the data folder's size, and how full the drive is. */
export function diskRow(env0: PanelEnv): Drawn<PanelEnv> {
  const bar = el("ui-progress", { label: "", value: 0, max: 1 });
  const value = new LiveProp(bar, "value");
  const max = new LiveProp(bar, "max");
  const label = new LiveProp(bar, "label");
  const barTone = new LiveProp(bar, "tone");
  const f0 = frame(env0, "disk", bar);
  const update = (env: PanelEnv): MutationRecord[] => {
    const { formats: f, words: w, state } = env;
    const d = state.disk;
    const tone = rowAlert(state.alerts, "disk") ? "warning" : null;
    const out = [...f0.href.set(rowHref("disk", state.alerts)), ...f0.linkTone.set(tone), ...f0.figureTone.set(tone), ...barTone.set(tone)];
    const vol = d !== null && d.measuring !== true ? d.volume : null;
    if (d === null || d.measuring === true) out.push(...f0.figure.set(d === null ? w.t("waiting") : w.t("diskMeasuring")), ...f0.sub.set(""));
    else {
      const data = d.dataFolder.size;
      out.push(
        ...f0.figure.set(vol ? w.t("diskFigure", { free: f.bytes(vol.free) }) : f.bytes(data)),
        ...f0.sub.set(vol ? w.t("diskSub", { size: f.bytes(data) }) : ""),
      );
    }
    // An unknown drive is an indeterminate bar (value null) rather than an empty one.
    return [
      ...out,
      ...value.set(vol ? vol.total - vol.free : null),
      ...max.set(vol ? Math.max(vol.total, 1) : 1),
      ...label.set(vol ? w.t("diskBar", { free: f.bytes(vol.free), total: f.bytes(vol.total) }) : w.t("disk")),
    ];
  };
  return { node: f0.node, update };
}

/** The row for `id`. */
export const metricRow = (env0: PanelEnv, id: RowId): Drawn<PanelEnv> => (id === "disk" ? diskRow(env0) : usageRow(env0, id));

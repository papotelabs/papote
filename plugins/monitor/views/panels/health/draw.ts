// The Papote's health panel's tree (mockup monitor-plugin#dashboard): the alert line while an alert
// holds, one row per shown row (its name a link to its page, its figure, a sparkline or the drive's
// bar) and the footer. Built once per shape (locale, width, rows), then updated in place with
// `LiveText`/`LiveProp`, so a poll never takes the focus off a link.

import { el, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import { CPU, PEAK_CPU, PEAK_RSS, RANGE_SECONDS, RSS, T, type Point } from "../../shared/answers.ts";
import { areaChart, niceMax } from "../../shared/chart.ts";
import type { Formats } from "../../shared/format.ts";
import { Holder, LiveProp, LiveText, type Drawn } from "../../shared/live.ts";
import { CPU_COLOR, MEMORY_COLOR } from "../../shared/palette.ts";
import { column, stats, times } from "../../shared/series.ts";
import type { SharedWords } from "../../shared/strings.ts";
import { alertLine, footer, isWide, monitorHref, rowAlert, rowHref, topConsumer, type RowId } from "./model.ts";
import type { PanelSource, PanelState } from "./poll.ts";
import type { HealthWords } from "./strings.ts";

/** The sparklines' drawn size: the shell scales them down to the panel's width, in a frame at least
 *  about 50 px tall whatever is drawn, so a shorter drawing saves no room. */
const SPARK_WIDTH = 480;
const SPARK_HEIGHT = 32;
/** The mockup's amber for a row over its alert (`.mp-row.warn`). */
const WARN_COLOR = "#b07a12";

export interface PanelEnv {
  state: PanelState;
  words: HealthWords;
  shared: SharedWords;
  formats: Formats;
  columns: number;
  /** Unix seconds. */
  now: number;
}

interface Row {
  node: ElementNode;
  update(env: PanelEnv): MutationRecord[];
}

/** A row's frame: its name as a link, its figure and the line under it, `graphic` below, the top consumer when wide. */
function frame(env: PanelEnv, id: RowId, graphic: ElementNode) {
  const href = rowHref(id, env.state.alerts);
  const link = el("ui-link", { href }, [env.words.t(id)]);
  const figure = new LiveText("");
  const figureText = el("ui-text", { emphasis: "high" }, [figure.node]);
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

function spark(label: string) {
  const node = el("ui-svg", { svg: "", label, zoom: false });
  return { node, svg: new LiveProp(node, "svg"), label: new LiveProp(node, "label") };
}

/** The x span: the range back from the last sample (else the last point, else now). */
function spanOf(env: PanelEnv, points: readonly Point[]): { from: number; to: number } {
  const to = env.state.processes?.sampledAt ?? points.at(-1)?.[T] ?? env.now;
  return { from: to - RANGE_SECONDS[env.state.range], to };
}

const rangeWord = (env: PanelEnv) => env.shared.t(`range.${env.state.range}`);

/** The CPU or memory row: the total now and its sparkline, amber with its bar while its alert holds. */
function usageRow(env0: PanelEnv, id: "cpu" | "memory"): Row {
  const chart = spark("");
  const f0 = frame(env0, id, chart.node);
  const update = (env: PanelEnv): MutationRecord[] => {
    const { formats: f, words: w, state } = env;
    // Before the first sample the totals are zeros, not a reading.
    const p = state.processes?.sampledAt != null ? state.processes : null;
    const alert = rowAlert(state.alerts, id);
    const points = state.history?.total ?? [];
    const col = id === "cpu" ? CPU : RSS;
    const s = stats(points, col, id === "cpu" ? PEAK_CPU : PEAK_RSS);
    const settings = state.alerts?.settings;
    const threshold = alert ? (id === "cpu" ? settings?.cpu.percent : alert.id === "process" ? undefined : settings?.memory.bytes ?? undefined) : undefined;
    const now = id === "cpu" ? p?.totals.cpuPercent : p?.totals.rssBytes;
    const top = Math.max(s.peak?.value ?? 0, now ?? 0, threshold ?? 0);
    const { from, to } = spanOf(env, points);
    const total = p?.machine.memoryBytes ?? 0;
    const consumer = topConsumer(p, id);
    const figure = p ? (id === "cpu" ? f.percent(p.totals.cpuPercent) : f.bytes(p.totals.rssBytes)) : w.t("waiting");
    const sub = !p ? "" : id === "cpu" ? (p.machine.cpus > 0 ? w.plural("cores", p.machine.cpus) : "")
      : total > 0 ? w.t("memorySub", { share: f.percent((p.totals.rssBytes / total) * 100), total: f.bytes(total) }) : "";
    const tone = alert ? "warning" : null;
    return [
      ...f0.figure.set(figure),
      ...f0.sub.set(sub),
      ...f0.setTop(consumer ? w.t("top", { name: consumer.name }) : ""),
      ...f0.href.set(rowHref(id, state.alerts)),
      ...f0.linkTone.set(tone),
      ...f0.figureTone.set(tone),
      ...chart.svg.set(areaChart({
        width: SPARK_WIDTH, height: SPARK_HEIGHT, times: times(points), from, to,
        series: [{ color: alert ? WARN_COLOR : id === "cpu" ? CPU_COLOR : MEMORY_COLOR, values: column(points, col) }],
        max: niceMax(Math.max(id === "cpu" ? 10 : 1, top * 1.1)),
        ...(threshold !== undefined ? { threshold } : {}),
      })),
      ...chart.label.set(w.t(id === "cpu" ? "cpuChart" : "memoryChart", { range: rangeWord(env) })),
    ];
  };
  return { node: f0.node, update };
}

/** The disk row: the drive's free space, the data folder's size, and how full the drive is. */
function diskRow(env0: PanelEnv): Row {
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

/** The alert line: the first alert that holds (memory, process, cpu, disk order), with "Show it". */
function alertBox(env0: PanelEnv): Drawn<PanelEnv> {
  const lead = new LiveText("");
  const rest = new LiveText("");
  const show = el("ui-link", { href: "" }, [env0.words.t("showIt")]);
  const href = new LiveProp(show, "href");
  const node = el("ui-panel", { tone: "warning", label: env0.words.t("alertIcon") }, [
    el("ui-row", { gap: 1, align: "center", wrap: true, pad: 1 }, [
      el("ui-badge", { icon: "triangle-alert", tone: "warning" }, [lead.node]),
      el("ui-text", { size: "small" }, [rest.node]),
      el("ui-text", { size: "small" }, [show]),
    ]),
  ]);
  const update = (env: PanelEnv): MutationRecord[] => {
    const a = env.state.alerts;
    const first = a?.active[0];
    if (!a || !first) return [];
    const line = alertLine(first, a, env.formats, env.words, env.now);
    return [...lead.set(line.lead), ...rest.set(line.rest), ...href.set(line.href)];
  };
  return { node, update };
}

/** The line above the rows: reading the first answer, or why a read failed. */
function noticeOf(env: PanelEnv): Drawn<PanelEnv> {
  const msgs = noticeMessages(env);
  if (msgs === "loading") return { node: el("ui-row", { gap: 2, align: "center" }, [el("ui-spinner", { label: env.words.t("loading") }), el("ui-text", { size: "small" }, [env.words.t("loading")])]), update: () => [] };
  return { node: el("ui-stack", { gap: 1 }, msgs.map((t) => el("ui-text", { size: "small", tone: "danger" }, [t]))), update: () => [] };
}

const SOURCES: readonly PanelSource[] = ["processes", "history", "disk", "alerts"];

function noticeMessages(env: PanelEnv): string[] | "loading" {
  const failed = SOURCES.flatMap((s) => {
    const e = env.state.errors[s];
    return e ? [e.message === null ? env.words.t("badShape") : env.words.t("readFailed", { message: e.message })] : [];
  });
  if (failed.length > 0) return [...new Set(failed)];
  return env.state.alerts === null && env.state.processes === null && env.state.disk === null ? "loading" : [];
}

/** The footer, shown while no alert holds: the alert line says it then, and three rows have no room for both. */
function footerOf(env0: PanelEnv): Drawn<PanelEnv> {
  const text = new LiveText("");
  const node = el("ui-row", { gap: 2, align: "center", justify: "between", wrap: true }, [
    el("ui-text", { size: "small" }, [text.node]),
    el("ui-text", { size: "small" }, [el("ui-link", { href: monitorHref() }, [env0.words.t("openMonitor")])]),
  ]);
  return { node, update: (env) => text.set(footer(env.state.processes, env.words)) };
}

const nothing = (): Drawn<PanelEnv> => ({ node: el("ui-stack", { gap: 0 }), update: () => [] });

/** The whole panel for `rows`; `update` sends only what changed. */
export function buildPanel(env0: PanelEnv, rows: readonly RowId[]): Drawn<PanelEnv> {
  const notice = new Holder<PanelEnv>();
  const alert = new Holder<PanelEnv>();
  const foot = new Holder<PanelEnv>();
  const drawn = rows.map((id) => (id === "disk" ? diskRow(env0) : usageRow(env0, id)));
  const node = el("ui-stack", { gap: 1 }, [notice.node, alert.node, ...drawn.map((r) => r.node), foot.node]);
  const update = (env: PanelEnv): MutationRecord[] => {
    const msgs = noticeMessages(env);
    const hasAlert = (env.state.alerts?.active.length ?? 0) > 0;
    return [
      ...notice.show(msgs === "loading" ? "loading" : msgs.join("|"), noticeOf, env),
      ...alert.show(hasAlert ? "alert" : "none", hasAlert ? alertBox : nothing, env),
      ...drawn.flatMap((r) => r.update(env)),
      ...foot.show(hasAlert ? "none" : "footer", hasAlert ? nothing : footerOf, env),
    ];
  };
  return { node, update };
}

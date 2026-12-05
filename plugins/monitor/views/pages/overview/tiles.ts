// The Overview's three tiles (mockup monitor-plugin#overview, `.tile`): CPU, memory and disk, each
// with its state (normal, or alert in the warning tone while its alert holds), its figure, a chart
// and two footer lines, the second the alert's bar, its title a link to its page. Built once, then
// updated in place.
//
// The memory bar has no alert mark: `ui-progress` draws no threshold, and a `ui-svg` meter is a
// framed box at least 48 px tall, too heavy for a tile.

import { el, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import { CPU, PEAK_CPU, PEAK_RSS, RSS, alertOf, type AlertId } from "../../shared/answers.ts";
import { CHART_WIDTH, areaChart, niceMax } from "../../shared/chart.ts";
import { LiveProp, LiveText, type Drawn } from "../../shared/live.ts";
import type { PageEnv, PageId } from "../../shared/page.ts";
import { CPU_COLOR, MEMORY_COLOR } from "../../shared/palette.ts";
import { column, span, stats, times } from "../../shared/series.ts";
import type { AlertWords } from "../alerts/strings.ts";
import { footer } from "../alerts/text.ts";
import type { OverviewWords } from "./strings.ts";

const SPARK_HEIGHT = 88;

interface Tile {
  node: ElementNode;
  figure: LiveText;
  sub: LiveText;
  left: LiveText;
  right: LiveText;
  href: LiveProp<"ui-link", "href">;
  /** The state badge's records: normal, or alert while the tile's alert holds. */
  state(e: PageEnv): MutationRecord[];
}

/** A tile's frame: the title (a link to `page`), the state badge of alert `id`, the figure, `charts`, the footer. */
function tile(env: PageEnv, title: string, id: AlertId, aw: AlertWords, page: PageId, charts: ElementNode[]): Tile {
  const figure = new LiveText("");
  const sub = new LiveText("");
  const left = new LiveText("");
  const right = new LiveText("");
  const link = el("ui-link", { href: env.href(page) }, [title]);
  const stateText = new LiveText(aw.t("normal"));
  const badge = el("ui-badge", { tone: "success" }, [stateText.node]);
  const tone = new LiveProp(badge, "tone");
  const icon = new LiveProp(badge, "icon");
  const node = el("ui-panel", { label: title }, [
    el("ui-stack", { gap: 2, pad: 3 }, [
      el("ui-row", { gap: 2, align: "center", justify: "between" }, [
        el("ui-text", { size: "small", emphasis: "high" }, [link]),
        badge,
      ]),
      el("ui-row", { gap: 2, align: "end", wrap: true }, [
        el("ui-text", { size: "large", emphasis: "high" }, [figure.node]),
        el("ui-text", { size: "small", emphasis: "low" }, [sub.node]),
      ]),
      ...charts,
      el("ui-row", { gap: 2, justify: "between", wrap: true }, [
        el("ui-text", { size: "small", emphasis: "low" }, [left.node]),
        el("ui-text", { size: "small", emphasis: "low" }, [right.node]),
      ]),
    ]),
  ]);
  const state = (e: PageEnv): MutationRecord[] => {
    const on = alertOf(e.state.alerts, id) !== null;
    return [...stateText.set(aw.t(on ? "alert" : "normal")), ...tone.set(on ? "warning" : "success"), ...icon.set(on ? "triangle-alert" : null)];
  };
  return { node, figure, sub, left, right, href: new LiveProp(link, "href"), state };
}

/** A bar (`ui-progress`): its value, its maximum and its accessible name. */
function bar(): { node: ElementNode<"ui-progress">; value: LiveProp<"ui-progress", "value">; max: LiveProp<"ui-progress", "max">; label: LiveProp<"ui-progress", "label"> } {
  const node = el("ui-progress", { label: "", value: 0, max: 1 });
  return { node, value: new LiveProp(node, "value"), max: new LiveProp(node, "max"), label: new LiveProp(node, "label") };
}

/** A `ui-svg` for a chart, empty until its first update, without the zoom toolbar. */
function chart(label: string): { node: ElementNode<"ui-svg">; svg: LiveProp<"ui-svg", "svg">; label: LiveProp<"ui-svg", "label"> } {
  const node = el("ui-svg", { svg: "", label, zoom: false });
  return { node, svg: new LiveProp(node, "svg"), label: new LiveProp(node, "label") };
}

const rangeWord = (env: PageEnv) => env.words.t(`range.${env.state.range}`);

/** The non-empty parts joined with " · ". */
const joined = (...parts: string[]): string => parts.filter((x) => x !== "").join(" · ");

export function cpuTile(env: PageEnv, w: OverviewWords, aw: AlertWords): Drawn<PageEnv> {
  const spark = chart("");
  const t = tile(env, w.t("cpu"), "cpu", aw, "processes", [spark.node]);
  const update = (e: PageEnv): MutationRecord[] => {
    const f = e.formats;
    const p = e.state.processes;
    const points = e.state.history?.total ?? [];
    const s = stats(points, CPU, PEAK_CPU);
    const { from, to } = span(e.state, e.now);
    const cpus = p?.machine.cpus ?? 0;
    const busy = p ? Math.round((p.totals.cpuPercent / 100) * cpus * 10) / 10 : 0;
    const settings = e.state.alerts?.settings ?? null;
    // The scale reaches the alert's line, so the sparkline shows how far below it CPU runs (mockup).
    const threshold = settings?.cpu.on ? settings.cpu.percent : undefined;
    const max = niceMax(Math.max(10, (s.peak?.value ?? 0) * 1.1, threshold ?? 0));
    return [
      ...t.state(e),
      ...t.figure.set(p ? f.percent(p.totals.cpuPercent) : ""),
      ...t.sub.set(p && cpus > 0 ? w.t("cpuSub", { cores: w.plural("cores", cpus), busy: w.plural("busy", busy) }) : ""),
      ...spark.svg.set(areaChart({ width: CHART_WIDTH, height: SPARK_HEIGHT, times: times(points), from, to, series: [{ color: CPU_COLOR, values: column(points, CPU) }], max, ...(threshold !== undefined ? { threshold } : {}) })),
      ...spark.label.set(w.t("cpuChart", { range: rangeWord(e) })),
      ...t.left.set(joined(
        s.avg !== null ? w.t("avg", { value: f.percent(s.avg) }) : "",
        s.peak ? w.t("peakAt", { value: f.percent(s.peak.value), time: f.time(s.peak.time) }) : "",
      )),
      ...t.right.set(footer("cpu", settings, f, aw)),
      ...t.href.set(e.href("processes")),
    ];
  };
  return { node: t.node, update };
}

export function memoryTile(env: PageEnv, w: OverviewWords, aw: AlertWords): Drawn<PageEnv> {
  const share_ = bar();
  const spark = chart("");
  const t = tile(env, w.t("memory"), "memory", aw, "memory", [share_.node, spark.node]);
  const update = (e: PageEnv): MutationRecord[] => {
    const f = e.formats;
    const p = e.state.processes;
    const total = p?.machine.memoryBytes ?? 0;
    const rss = p?.totals.rssBytes ?? 0;
    const share = total > 0 ? f.percent((rss / total) * 100) : "";
    const points = e.state.history?.total ?? [];
    const s = stats(points, RSS, PEAK_RSS);
    const { from, to } = span(e.state, e.now);
    const rssLine = p ? w.plural("rss", p.totals.processes) : "";
    return [
      ...t.state(e),
      ...t.figure.set(p ? f.bytes(rss) : ""),
      ...t.sub.set(p && total > 0 ? w.t("memorySub", { total: f.bytes(total), share }) : ""),
      ...share_.value.set(rss),
      ...share_.max.set(Math.max(total, 1)),
      ...share_.label.set(w.t("memoryMeter", { share })),
      ...spark.svg.set(areaChart({ width: CHART_WIDTH, height: SPARK_HEIGHT, times: times(points), from, to, series: [{ color: MEMORY_COLOR, values: column(points, RSS) }], max: niceMax((s.peak?.value ?? rss) * 1.15) })),
      ...spark.label.set(w.t("memoryChart", { range: rangeWord(e) })),
      ...t.left.set(s.change !== null ? w.t("rssChange", { rss: rssLine, change: f.bytesChange(s.change), range: rangeWord(e) }) : rssLine),
      ...t.right.set(footer("memory", e.state.alerts?.settings ?? null, f, aw)),
      ...t.href.set(e.href("memory")),
    ];
  };
  return { node: t.node, update };
}

export function diskTile(env: PageEnv, w: OverviewWords, aw: AlertWords): Drawn<PageEnv> {
  const used = bar();
  const t = tile(env, w.t("disk"), "disk", aw, "disk", [used.node]);
  const update = (e: PageEnv): MutationRecord[] => {
    const f = e.formats;
    const d = e.state.disk;
    const always = [...t.state(e), ...t.right.set(footer("disk", e.state.alerts?.settings ?? null, f, aw)), ...t.href.set(e.href("disk"))];
    if (!d || d.measuring === true) {
      return [...t.figure.set(""), ...t.sub.set(d ? w.t("diskMeasuring") : ""), ...used.value.set(null), ...used.label.set(w.t("diskMeasuring")), ...t.left.set(""), ...always];
    }
    const v = d.volume;
    const ws = d.inWorkspaces;
    return [
      ...t.figure.set(f.bytes(d.dataFolder.size)),
      ...t.sub.set(!d.dataFolder.found ? w.t("diskMissing") : ws > 0 ? w.t("diskSubWorkspaces", { size: f.bytes(ws) }) : w.t("diskSub")),
      ...used.value.set(v ? v.total - v.free : 0),
      ...used.max.set(Math.max(v?.total ?? 1, 1)),
      ...used.label.set(v ? w.t("diskUsed", { mount: v.mount, share: f.percent(((v.total - v.free) / Math.max(v.total, 1)) * 100) }) : w.t("diskNoVolume")),
      ...t.left.set(joined(
        v ? w.t("diskFree", { free: f.bytes(v.free), total: f.bytes(v.total), mount: v.mount }) : w.t("diskNoVolume"),
        d.dataFolder.change !== null ? w.t("diskChange", { change: f.bytesChange(d.dataFolder.change) }) : "",
      )),
      ...always,
    ];
  };
  return { node: t.node, update };
}

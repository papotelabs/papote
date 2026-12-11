// The Processes page's drawer (mockup monitor-plugin#processes, `.drawer`): one process, chosen
// by the address (`/monitor/processes/<pid>`). Its `ui-page-header` (name, state, PID, Close), its kind, parent, start, CPU and memory now and
// over the range, the alert's note when an active alert names it, a memory chart from `history` with its `pid` and `startedAt`, its command line,
// and **See on Memory**. Read-only: Monitor stops nothing.
//
// Copy PID and Copy command line are `ui-copy-button`s (the plugin's `clipboard.write` grant).
// "Started by" names the owner (owner.ts); an agent session's next step is its conversation's,
// with Open the conversation.

import { el, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import { CPU, PEAK_CPU, PEAK_RSS, RSS, asProcessHistory, type Point, type Proc } from "../../shared/answers.ts";
import { LiveChart, niceMax } from "../../shared/chart.ts";
import { Holder, LiveProp, LiveText, type Drawn } from "../../shared/live.ts";
import type { PageEnv } from "../../shared/page.ts";
import { KIND_COLOR } from "../../shared/palette.ts";
import { gapped, span, stats, type Stats } from "../../shared/series.ts";
import { commandLine, othersOf, readQuery } from "./model.ts";
import { hasNextStep, nextStepNode, ownerCell, ownerHref, ownerKey, startedByNode } from "./owner.ts";
import { alertsOn } from "../alerts/model.ts";
import type { AlertWords } from "../alerts/strings.ts";
import { culpritNote } from "../alerts/text.ts";
import type { ProcessesWords } from "./strings.ts";
import { KIND_ICON, dotOf } from "./table.ts";

const CHART_HEIGHT = 220;
/** How often an open drawer reads its process's history again, in seconds of samples. */
export const HISTORY_EVERY = 10;

export interface DrawerActions {
  close(): void;
  /** Draws the page again with the last env (an answer came). */
  redraw(): void;
}

type History =
  | { state: "loading" }
  | { state: "ok"; points: Point[] }
  | { state: "failed"; message: string };

/** A label and its value, one line of the details. */
function line(label: string, value: ElementNode): ElementNode {
  return el("ui-kv-item", { label }, [value]);
}

/** Some lines of the details as a key-value list, each value under its name. */
function facts(label: string, items: ElementNode[]): ElementNode {
  return el("ui-kv", { label, layout: "stacked" }, items);
}

function liveLine(label: string): { node: ElementNode; text: LiveText } {
  const text = new LiveText("");
  return { node: line(label, el("ui-text", { size: "small" }, [text.node])), text };
}

/** The parent: a link to its own details, or "none". */
function parentPart(w: ProcessesWords): (s: { e: PageEnv; parent: Proc | null; href: string }) => Drawn<{ e: PageEnv; parent: Proc | null; href: string }> {
  return ({ parent }) => {
    if (!parent) return { node: el("ui-text", { size: "small" }, [w.t("noParent")]), update: () => [] };
    const name = new LiveText("");
    const link = el("ui-link", { href: "" }, [name.node]);
    const href = new LiveProp(link, "href");
    return {
      node: el("ui-text", { size: "small" }, [link]),
      update: (s) => [...name.set(s.parent ? `${s.parent.name} ${String(s.parent.pid)}` : ""), ...href.set(s.href)],
    };
  };
}

/**
 * The drawer of process `pid`, built when the address names it. `procOf` finds it (and its parent)
 * in the last answer; a PID not running now keeps its drawer, said so, with its history.
 * `other` is the drawer of one of the computer's other processes (not Papote's): what is known of
 * it now, with no kind, parent, history or chart; it is built again when the process is not of the
 * same sort any more.
 */
export function processDrawer(pid: number, env: PageEnv, w: ProcessesWords, aw: AlertWords, actions: DrawerActions, other = false): Drawn<PageEnv> {
  let history: History = { state: "loading" };
  let asked: { key: string; at: number } | null = null;
  let inFlight = false;
  let startedAt = 0;


  const fetchIfDue = (e: PageEnv) => {
    // The computer's other processes have no history; wait for the first answer to know which sort it is.
    if (other || e.state.processes === null) return;
    const key = `${String(startedAt)}:${e.state.range}`;
    const now = e.state.processes?.sampledAt ?? e.now;
    if (inFlight || (asked?.key === key && now - asked.at < HISTORY_EVERY)) return;
    if (asked?.key !== key) history = { state: "loading" };
    asked = { key, at: now };
    inFlight = true;
    const args: Record<string, unknown> = { pid, range: e.state.range };
    if (startedAt > 0) args.startedAt = startedAt;
    e.call("history", args).then(
      (answer) => {
        const h = asProcessHistory(answer);
        history = h ? { state: "ok", points: h.points } : { state: "failed", message: w.t("chartEmpty") };
      },
      (err: unknown) => { history = { state: "failed", message: err instanceof Error ? err.message : String(err) }; },
    ).finally(() => {
      inFlight = false;
      // A drawer replaced meanwhile is not updated again, so this redraw sends nothing of it.
      actions.redraw();
    });
  };

  // The drawer's header: the process's name, its state as the badge, its PID, and Close.
  const header = el("ui-page-header", { title: "", meta: String(pid) }, [
    el("ui-page-toolbar", { label: w.t("drawerActions"), overflowLabel: w.t("moreActions"), items: [{ key: "close", label: w.t("close"), icon: "x", iconOnly: true }] }, [], {
      press: () => { actions.close(); },
    }),
  ]);
  const title = new LiveProp(header, "title");
  const pidText = new LiveProp(header, "meta");
  const state = new LiveProp(header, "badge");
  const gone = new Holder<string>();
  const alertBox = new Holder<string>();
  const kindText = new LiveText("");
  const kindBadge = el("ui-badge", { icon: "circle" }, [kindText.node]);
  const kindIcon = new LiveProp(kindBadge, "icon");
  const script = liveLine(w.t("script"));
  const scriptBox = new Holder<string>();
  const parent = new Holder<{ e: PageEnv; parent: Proc | null; href: string }>();
  const startedBy = new Holder<null>();
  const nextStep = new Holder<null>();
  const started = liveLine(w.t("started"));
  const cpu = liveLine(w.t("cpu"));
  const memory = liveLine(w.t("memory"));
  const chartTitle = new LiveText("");
  const chart = new LiveChart({ kind: "area", label: "", time: true, format: "bytes", peak: true, height: CHART_HEIGHT, series: [], x: [] });
  const chartNote = new LiveText("");
  const scale = new LiveText("");
  const from = new LiveText("");
  const to = new LiveText("");
  const command = new LiveText("");
  const copyPid = el("ui-copy-button", { text: String(pid), label: w.t("copyPid"), copiedLabel: w.t("copied"), size: "small" });
  const copyCommand = el("ui-copy-button", { text: "", label: w.t("copyCommand"), copiedLabel: w.t("copied"), size: "small", disabled: true });
  const commandText = new LiveProp(copyCommand, "text");
  const commandOff = new LiveProp(copyCommand, "disabled");
  const memoryLink = el("ui-link", { href: env.href("memory") }, [w.t("seeOnMemory")]);
  const memoryHref = new LiveProp(memoryLink, "href");

  // What only a Papote process has (a kind, a parent, a history, the Memory page) is left out of
  // the details of one of the computer's other processes.
  const kindLine = facts(w.t("kind"), [line(w.t("kind"), el("ui-row", { gap: 0 }, [kindBadge]))]);
  const parentLine = line(w.t("parent"), parent.node);
  const chartPart = el("ui-stack", { gap: 1 }, [
    el("ui-row", { gap: 2, justify: "between", wrap: true }, [
      el("ui-text", { size: "small", emphasis: "high" }, [chartTitle.node]),
      el("ui-text", { size: "small", emphasis: "low" }, [scale.node]),
    ]),
    chart.node,
    el("ui-row", { gap: 2, justify: "between" }, [
      el("ui-text", { size: "small", emphasis: "low" }, [from.node]),
      el("ui-text", { size: "small", emphasis: "low" }, [to.node]),
    ]),
    el("ui-text", { size: "small", emphasis: "low" }, [chartNote.node]),
  ]);
  const linkPart = el("ui-row", { gap: 2, wrap: true }, [memoryLink]);
  const papoteOnly = (part: ElementNode): ElementNode[] => (other ? [] : [part]);
  const startedByLine = line(w.t("startedBy"), startedBy.node);
  const details = facts(w.t("details"), [...papoteOnly(startedByLine), ...papoteOnly(parentLine), started.node, cpu.node, memory.node]);
  const commandFact = facts(w.t("commandLine"), [line(w.t("commandLine"), el("ui-text", { size: "small" }, [el("ui-code", {}, [command.node])]))]);

  const node = el("ui-panel", { label: w.t("drawer", { name: "", pid: String(pid) }) }, [
    header,
    el("ui-stack", { gap: 3, pad: 3 }, [
      gone.node,
      alertBox.node,
      ...papoteOnly(kindLine),
      scriptBox.node,
      details,
      ...papoteOnly(chartPart),
      commandFact,
      ...papoteOnly(nextStep.node),
      el("ui-row", { gap: 2, wrap: true }, [copyPid, copyCommand]),
      ...papoteOnly(linkPart),
    ]),
  ]);
  const panelLabel = new LiveProp(node, "label");

  /** What only a Papote process has: its kind, its parent. */
  const papoteDetails = (e: PageEnv, p: Proc | null): MutationRecord[] => {
    const parentPid = p?.parentPid ?? null;
    const parentProc = parentPid === null ? null : (e.state.processes?.processes ?? []).find((q) => q.pid === parentPid) ?? null;
    // Built again when what it says changes: a few words, a title renamed at most.
    const owner = p ? ownerCell(e, p, true) : null;
    const ownerShape = `${ownerKey(owner)}\n${JSON.stringify(p?.owner ?? null)}`;
    const step = hasNextStep(p) ? `step\n${ownerHref(e, p?.owner ?? null) ?? ""}` : "none";
    return [
      ...startedBy.show(ownerShape, () => ({ node: p ? startedByNode(e, p, w) : el("ui-stack", { gap: 0 }), update: () => [] }), null),
      ...nextStep.show(step, () => ({ node: p && step !== "none" ? nextStepNode(e, p, w) : el("ui-stack", { gap: 0 }), update: () => [] }), null),
      ...kindText.set(p ? e.words.t(`kind.${p.kind}`) : ""),
      ...kindIcon.set(p ? KIND_ICON[p.kind] : "circle"),
      ...parent.show(parentProc ? `p:${String(parentProc.pid)}` : "none", parentPart(w), { e, parent: parentProc, href: parentProc ? hrefTo(e, parentProc.pid) : "" }),
    ];
  };

  /** The memory chart and the link to the Memory page, of a Papote process. */
  const papoteChart = (e: PageEnv, p: Proc | null, points: Point[], top: number): MutationRecord[] => {
    const f = e.formats;
    const range = e.words.t(`range.${e.state.range}`);
    const { from: x0, to: x1 } = span(e.state, e.now);
    const line = gapped(points, RSS);
    return [
      ...chartTitle.set(w.t("memoryChart", { range })),
      ...scale.set(f.bytes(top)),
      ...chart.set({
        series: [{ name: w.t("memory"), color: KIND_COLOR[p?.kind ?? "other"], values: line.values }],
        x: line.x, from: x0, to: x1, max: top,
        label: w.t("memoryChartLabel", { name: p?.name ?? "", pid: String(pid), range }),
      }),
      ...from.set(f.time(x0)),
      ...to.set(f.time(x1)),
      ...chartNote.set(chartNoteText(history, points.length, w)),
      ...memoryHref.set(e.href("memory")),
    ];
  };

  /** The process the drawer shows; a Papote process that restarted (new start time) drops its answer asked. */
  const currentProc = (e: PageEnv): Proc | null => {
    if (other) return otherProcOf(e, pid);
    const p = (e.state.processes?.processes ?? []).find((q) => q.pid === pid) ?? null;
    if (p && p.startedAt !== startedAt) {
      startedAt = p.startedAt;
      asked = null;
    }
    return p;
  };

  /** The CPU and memory lines: only the figure now for another process, the history's for a Papote one. */
  const figuresOf = (e: PageEnv, p: Proc | null, cpuStats: Stats, mem: Stats): { cpu: string; memory: string } => {
    if (!p) return { cpu: "", memory: "" };
    if (other) return { cpu: valueNow(w, e.formats.percent(p.cpuPercent)), memory: valueNow(w, e.formats.bytes(p.rssBytes)) };
    return { cpu: cpuLine(p, cpuStats, e, w), memory: memoryLine(p, mem, e, w) };
  };

  const update = (e: PageEnv): MutationRecord[] => {
    const f = e.formats;
    const isOther = other;
    const p = currentProc(e);
    fetchIfDue(e);
    const points = history.state === "ok" ? history.points : [];
    const mem = stats(points, RSS, PEAK_RSS);
    const cpuStats = stats(points, CPU, PEAK_CPU);
    const top = niceMax(Math.max(mem.peak?.value ?? 0, p?.rssBytes ?? 0) * 1.15);
    const name = p?.name ?? "";
    const over = isOther ? undefined : alertsOn(e.state.alerts, pid)[0];
    const note = over ? culpritNote(over, p, e.state.processes?.totals.rssBytes ?? 0, f, aw) : "";
    const dotState = dotOf(p, over, w, aw);
    const goneKey = goneKeyOf(p, isOther);
    const cmd = p ? commandLine(p) : null;
    const figures = figuresOf(e, p, cpuStats, mem);
    return [
      ...title.set(p ? p.name : w.t("gone", { pid: String(pid) })),
      ...pidText.set(p ? String(pid) : null),
      ...panelLabel.set(w.t("drawer", { name, pid: String(pid) })),
      ...state.set(p ? { label: stateWord(dotState.tone, w, aw), tone: dotState.tone } : null),
      // The panel is built again when the text changes: it is a few words, and changes every sample at most.
      ...alertBox.show(note, (text) => ({ node: alertNode(text, over, aw), update: () => [] }), note),
      ...gone.show(goneKey, (state) => ({ node: goneNode(state, w), update: () => [] }), goneKey),
      ...(isOther ? [] : papoteDetails(e, p)),
      ...scriptBox.show(p?.script ? "script" : "none", (has) => ({ node: has ? facts(w.t("script"), [script.node]) : el("ui-stack", { gap: 0 }), update: () => [] }), p?.script ?? ""),
      ...script.text.set(p?.script ?? ""),
      ...started.text.set(p && p.startedAt > 0 ? w.t("startedValue", { when: f.when(p.startedAt, e.now), duration: f.duration(e.now - p.startedAt) }) : ""),
      ...cpu.text.set(figures.cpu),
      ...memory.text.set(figures.memory),
      ...(isOther ? [] : papoteChart(e, p, points, top)),
      ...command.set(p ? (cmd ?? w.t("noCommand")) : ""),
      ...commandText.set(cmd || ""),
      ...commandOff.set(!cmd),
    ];
  };
  return { node, update };
}

type Over = ReturnType<typeof alertsOn>[number] | undefined;

function goneKeyOf(p: Proc | null, isOther: boolean): "gone" | "other" | "here" {
  if (!p) return "gone";
  return isOther ? "other" : "here";
}

function goneNode(state: string, w: ProcessesWords): ElementNode {
  if (state === "here") return el("ui-stack", { gap: 0 });
  if (state === "other") return el("ui-text", { size: "small", emphasis: "low" }, [w.t("otherText")]);
  return el("ui-text", { size: "small", tone: "warning" }, [w.t("goneText")]);
}

function alertNode(text: string, over: Over, aw: AlertWords): ElementNode {
  if (text === "") return el("ui-stack", { gap: 0 });
  return el("ui-panel", { tone: "warning", label: aw.t(`over.${over?.id ?? "memory"}`) }, [
    el("ui-row", { gap: 2, pad: 2, align: "start" }, [el("ui-badge", { icon: "triangle-alert", tone: "warning" }, [aw.t("alert")]), el("ui-text", { size: "small" }, [text])]),
  ]);
}

/** The drawer's badge: the state the table's dot gives, in the legend's words. */
function stateWord(tone: "danger" | "success" | "neutral", w: ProcessesWords, aw: AlertWords): string {
  if (tone === "danger") return aw.t("overAlert");
  return w.t(tone === "success" ? "active" : "idle");
}

function chartNoteText(history: History, pointCount: number, w: ProcessesWords): string {
  if (history.state === "loading") return w.t("chartLoading");
  if (history.state === "failed") return w.t("chartFailed", { message: history.message });
  return pointCount === 0 ? w.t("chartEmpty") : "";
}

/** The one value known of another process: its figure now. */
function valueNow(w: ProcessesWords, value: string): string {
  return w.t("valueNow", { value });
}

/**
 * CPU now, its average over the history and its peak. History points are averages, so the peak
 * is the largest of theirs, the process's own over the range, and now.
 */
function cpuLine(p: Proc, s: Stats, e: PageEnv, w: ProcessesWords): string {
  const f = e.formats;
  const range = e.words.t(`range.${e.state.range}`);
  const peak = f.percent(Math.max(s.peak?.value ?? 0, p.peakCpuPercent, p.cpuPercent));
  return s.avg !== null
    ? w.t("cpuValue", { now: f.percent(p.cpuPercent), avg: f.percent(s.avg), peak, range })
    : w.t("cpuNow", { now: f.percent(p.cpuPercent), peak, range });
}

/** Memory now and its peak: at its time when the history holds it, else over the range. */
function memoryLine(p: Proc, s: Stats, e: PageEnv, w: ProcessesWords): string {
  const f = e.formats;
  const own = Math.max(p.peakRssBytes, p.rssBytes);
  if (s.peak && s.peak.value >= own) return w.t("memoryValue", { now: f.bytes(p.rssBytes), peak: f.bytes(s.peak.value), time: f.time(s.peak.time) });
  return w.t("memoryNow", { now: f.bytes(p.rssBytes), peak: f.bytes(own), range: e.words.t(`range.${e.state.range}`) });
}

/** Process `pid` as one of the computer's others in the last answer, when "All processes" is on; null when it is Papote's or not listed. */
function otherProcOf(e: PageEnv, pid: number): Proc | null {
  if ((e.state.processes?.processes ?? []).some((x) => x.pid === pid)) return null;
  return othersOf(e.state.processes, readQuery(e.query)).find((x) => x.pid === pid) ?? null;
}

/** Whether `pid` is one of the computer's other processes in the last answer (and not Papote's). */
export const isOtherPid = (e: PageEnv, pid: number): boolean => otherProcOf(e, pid) !== null;

/** The address's own query: the range is the frame's, added by `href` and `go`. */
export function ownQuery(e: PageEnv): Record<string, string> {
  const { range: _range, ...own } = e.query;
  return own;
}

/** The address of process `pid`'s drawer, keeping the page's query. */
export function hrefTo(e: PageEnv, pid: number): string {
  return e.href("processes", [String(pid)], ownQuery(e));
}

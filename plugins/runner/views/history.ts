// History, the selected script's past runs (wiki: Runner plugin, The Runner tab; the mockup's
// `history` page): a table of its runs, newest first, with when each started, how long it took,
// how it ended and who started it (you, or "an agent: <conversation title>"); the log column opens
// a run's stored log below, which the tab places itself (runLog.ts), under a head with **Delete
// log**. The live run's row leads back to Run. A run whose log went keeps its row, "log removed".
// In a narrow table the run id, the duration and who started it hide (`hideBelow`).

import { el, type Child, type ElementNode } from "@papote/plugin/view";
import { endShown, type PastRun } from "./historyModel.ts";
import type { Strings } from "./strings.ts";

export interface HistoryActions {
  /** Opens a run's stored log below the table. */
  open(run: string): void;
  /** Back to the Run tab, where the live run is. */
  toRun(): void;
  askDeleteLog(run: PastRun): void;
  cancelDeleteLog(): void;
  confirmDeleteLog(run: string): void;
}

export interface HistoryState {
  name: string;
  /** Null while the first read is under way. */
  runs: PastRun[] | null;
  error: string | null;
  /** The run whose log is open below. */
  opened: string | null;
}

function ended(r: PastRun, w: Strings): ElementNode {
  const end = endShown(r);
  if (end.kind === "live") return el("ui-status", { state: "running" }, [w.t("state.running")]);
  if (end.kind === "restart") return el("ui-text", { size: "small", emphasis: "low" }, [w.t("hist.endedOnRestart")]);
  const state = w.t(`state.${end.state}`);
  const text = end.code !== null && end.state !== "succeeded" ? w.t("hist.stateCode", { state, code: String(end.code) }) : state;
  return el("ui-status", { state: end.state }, [text]);
}

/** How long a run took; a live one's length so far is a `ui-time` the shell keeps counting. */
function took(r: PastRun, w: Strings): Child {
  if (r.state === "running" || r.state === "stopping") return el("ui-time", { at: r.startedAt, mode: "duration", precision: "minute" });
  return w.duration((r.endedAt ?? r.startedAt) - r.startedAt);
}

function by(r: PastRun, w: Strings): string {
  if (r.owner !== "agent") return w.t("hist.byYou");
  return r.title ? w.t("hist.byAgentTitled", { title: r.title }) : w.t("hist.byAgent");
}

/** The log column: live in Run, open, a size to open, or removed. */
function logCell(r: PastRun, s: HistoryState, w: Strings, a: HistoryActions): Child {
  if (r.state === "running" || r.state === "stopping") {
    return el("ui-button", { size: "small", emphasis: "low", icon: "play" }, [w.t("hist.live")], { press: () => a.toRun() });
  }
  if (r.log === "removed") return el("ui-text", { size: "small", emphasis: "low" }, [w.t("hist.logRemoved")]);
  const size = w.bytes(r.logSize);
  if (r.id === s.opened) return el("ui-text", { size: "small", emphasis: "high" }, [w.t("hist.open", { size })]);
  return el("ui-button", { size: "small", emphasis: "low", icon: "file-text" }, [size], { press: () => a.open(r.id) });
}

function row(r: PastRun, s: HistoryState, w: Strings, now: number, a: HistoryActions): ElementNode {
  return el("ui-table-row", {}, [el("ui-code", {}, [r.id]), w.when(r.startedAt, now), took(r, w), ended(r, w), by(r, w), logCell(r, s, w, a)]);
}

/** The table of the script's runs, or why there is none. */
export function historyTable(s: HistoryState, w: Strings, now: number, a: HistoryActions): ElementNode {
  if (s.error) return el("ui-text", { size: "small", tone: "warning" }, [w.t("hist.problem", { reason: s.error })]);
  if (s.runs === null) return el("ui-text", { size: "small", emphasis: "low" }, [w.t("hist.reading")]);
  if (s.runs.length === 0) return el("ui-empty", { title: w.t("hist.emptyTitle"), text: w.t("hist.emptyText", { name: s.name }), icon: "clock" });
  // In a narrow table the run id, the duration and who started it are left out (`hideBelow`).
  const columns = [
    { label: w.t("hist.run"), hideBelow: "regular" as const },
    { label: w.t("hist.started") },
    { label: w.t("hist.took"), hideBelow: "regular" as const },
    { label: w.t("hist.exit") },
    { label: w.t("hist.by"), hideBelow: "regular" as const },
    { label: w.t("hist.log") },
  ];
  return el("ui-table", { label: w.t("hist.label", { name: s.name }), columns }, s.runs.map((r) => row(r, s, w, now, a)));
}

/** Above an opened past log: which run it is, and **Delete log**. */
export function pastHead(r: PastRun, busy: boolean, w: Strings, a: HistoryActions): ElementNode {
  return el("ui-row", { justify: "between", align: "center", gap: 2, wrap: true, padInline: 4, padBlock: 2 }, [
    el("ui-badge", { icon: "clock" }, [w.t("hist.stored", { id: r.id })]),
    el("ui-button", { size: "small", emphasis: "low", tone: "danger", icon: "trash-2", disabled: busy }, [w.t("hist.deleteLog")], { press: () => a.askDeleteLog(r) }),
  ]);
}

/** **Delete log**'s confirmation. */
export function deleteLogDialog(r: PastRun, w: Strings, a: HistoryActions): ElementNode {
  return el(
    "ui-confirm",
    { open: true, title: w.t("hist.deleteTitle", { id: r.id }), text: w.t("hist.deleteText"), confirmLabel: w.t("hist.deleteLog"), cancelLabel: w.t("cancel"), tone: "danger" },
    [],
    { confirm: () => a.confirmDeleteLog(r.id), close: () => a.cancelDeleteLog() },
  );
}

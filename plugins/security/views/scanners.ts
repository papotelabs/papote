// The Security tab's list of scanners (wiki: Security plugin › The tab), drawn as Papote's
// Settings › Plugins list is: one compact row each, its name, its state and the count of its open
// findings, with an All scanners row on top and one for the built-in leak checks. Selecting a row
// filters the right side to it. Also each scanner's state badge and its actions, which the right
// side's head shows for the selected scanner.

import { LiveProp, el, type Child, type Drawn, type ElementNode, type StatusState } from "@papote/plugin/view";
import { ALL, BUILTIN, claimsZero, isActive, shownCount, type ChecksState, type ScanState, type Sources } from "./model.ts";
import { settingOf, type Ui } from "./parts.ts";
import type { SecurityWords } from "./strings.ts";

/**
 * "done" on the shared vocabulary: it says the run ended, never that all is well, so success only
 * when a zero may be claimed for the source (`claimsZero`) and nothing is open.
 */
const done = (w: SecurityWords, open: number, claimed: boolean): [string, StatusState] => [w.t("stateDone"), claimed && open === 0 ? "succeeded" : "idle"];

/** A scanner's state in the locale's words and on the shared vocabulary; `open`: its open findings. */
export function stateOf(w: SecurityWords, scan: ScanState, open = 0): [string, StatusState] {
  switch (scan.state) {
    case "running":
      return [w.t("stateRunning"), "running"];
    case "queued":
      return [w.t("stateQueued"), "running"];
    case "done":
      return scan.fresh ? done(w, open, claimsZero({ checks: null, scans: [scan] }, scan.id)) : [w.t("stateOutOfDate"), "warning"];
    case "failed":
      return [w.t("stateFailed"), "failed"];
    case "interrupted":
      return [w.t("stateInterrupted"), "warning"];
    case "stopped":
      return [w.t("stateStopped"), "stopped"];
    case "unavailable":
      return [w.t("stateUnavailable"), "idle"];
    case "notRun":
      return [scan.on ? w.t("stateNotRun") : w.t("stateOff"), "idle"];
    default:
      return [scan.state, "idle"];
  }
}

/** The built-in checks' state, as a scanner's. */
export function checksStateOf(w: SecurityWords, checks: ChecksState, open = 0): [string, StatusState] {
  switch (checks.state) {
    case "running":
      return [w.t("stateRunning"), "running"];
    case "failed":
      return [w.t("stateFailed"), "failed"];
    case "interrupted":
      return [w.t("stateInterrupted"), "warning"];
    case "outOfDate":
      return [w.t("stateOutOfDate"), "warning"];
    case "done":
      return done(w, open, claimsZero({ checks, scans: [] }, BUILTIN));
    default:
      return [w.t("stateNotRun"), "idle"];
  }
}

const badge = ([label, state]: [string, StatusState]): ElementNode => el("ui-status", { state }, [label]);

/** A scanner's state as a badge; `open`: its open findings. */
export const stateBadge = (w: SecurityWords, scan: ScanState, open = 0): ElementNode => badge(stateOf(w, scan, open));

/** The built-in checks' state as a badge. */
export const checksBadge = (w: SecurityWords, checks: ChecksState, open = 0): ElementNode => badge(checksStateOf(w, checks, open));

/** The label of a scanner's run button. */
export function runLabel(scan: ScanState, w: SecurityWords): string {
  if (scan.state === "notRun") return w.t("run");
  return scan.state === "unavailable" ? w.t("tryAgain") : w.t("runAgain");
}

/**
 * A scanner's run button: high while its result says nothing of the repository as it is, unless
 * `low` (one of several lines that each have one, under All scanners).
 */
export function runButton(ui: Ui, scan: ScanState, low = false): ElementNode {
  const quiet = low || (scan.state === "done" && scan.fresh) || scan.state === "unavailable";
  return el("ui-button", { size: "small", emphasis: quiet ? "low" : "high", disabled: ui.loading }, [runLabel(scan, ui.w)], { press: () => ui.run(scan.id) });
}

export function stopButton(ui: Ui, scan: ScanState): ElementNode {
  return el("ui-button", { size: "small", emphasis: "low", tone: "danger", disabled: ui.loading }, [ui.w.t("stop")], { press: () => ui.stop([scan.id]) });
}

/** A scanner's actions: Stop while it runs, Run (again) when it is on, the way to its own setting when off. */
export function scannerActions(ui: Ui, scan: ScanState): Child[] {
  const { w } = ui;
  if (isActive(scan)) return [stopButton(ui, scan)];
  if (scan.on) return [runButton(ui, scan)];
  return [
    scan.id === "trufflehog"
      ? el("ui-button", { size: "small", emphasis: "low" }, [w.t("turnOn")], { press: () => ui.askConsent() })
      : el("ui-link", { href: settingOf(scan.id) }, [w.t("turnOn")]),
  ];
}

/** What the list shows: the states, and the open findings by what found them. */
export interface ListData {
  scans: ScanState[];
  checks: ChecksState | null;
  counts: ReadonlyMap<string, number>;
}

/** One row of the list: its key, its name, its state and its open findings, each when it has one to show. */
interface Row {
  key: string;
  label: string;
  state?: [string, StatusState];
  count?: number;
  dim?: boolean;
}

/** All scanners, the leak checks and each scanner; a count above zero always, a zero only once it may be claimed. */
function rowsOf(w: SecurityWords, data: ListData): Row[] {
  const sources: Sources = { checks: data.checks, scans: data.scans };
  const count = (source: string): { count?: number } => {
    const shown = shownCount(data.counts.get(source) ?? 0, claimsZero(sources, source));
    return shown === undefined ? {} : { count: shown };
  };
  const rows: Row[] = [{ key: ALL, label: w.t("allScanners"), ...count(ALL) }];
  if (data.checks) rows.push({ key: BUILTIN, label: w.t("leakChecks"), state: checksStateOf(w, data.checks, data.counts.get(BUILTIN) ?? 0), ...count(BUILTIN) });
  for (const scan of data.scans) rows.push({ key: scan.id, label: scan.label, state: stateOf(w, scan, data.counts.get(scan.id) ?? 0), dim: !scan.on, ...count(scan.id) });
  return rows;
}

/**
 * The list, built when the states or the findings change and kept while only the selection does,
 * so the row the person moved to keeps the keyboard focus; `update` sets the selected row.
 */
export function scannerList(ui: Ui, data: ListData): Drawn<string> {
  const { w } = ui;
  const rows = rowsOf(w, data).map((row) => {
    const parts: Child[] = row.state ? [badge(row.state)] : [];
    if (row.count !== undefined) parts.push(el("ui-badge", { tone: row.count > 0 ? "warning" : "neutral" }, [w.plural("openFindings", row.count)]));
    return el("ui-list-item", { key: row.key, label: row.label, ...(row.dim === undefined ? {} : { dim: row.dim }) }, parts);
  });
  const node = el("ui-item-list", { label: w.t("scannersPane"), density: "compact", selected: [] }, rows, {
    select: (e) => {
      if (e.key) ui.select(e.key);
    },
  });
  const selected = new LiveProp(node, "selected");
  return { node, update: (scope) => selected.set([scope]) };
}

/**
 * The list at the compact size: one select above the findings, each option a row's name, state
 * and open findings. Every scanner is one press away and the findings keep the height.
 */
export function scannerSelect(ui: Ui, data: ListData): Drawn<string> {
  const { w } = ui;
  const options = rowsOf(w, data).map((row) => {
    const facts = [row.label, row.state?.[0], row.count === undefined ? undefined : w.plural("openFindings", row.count)];
    return { value: row.key, label: facts.filter((f) => f !== undefined).join(" · ") };
  });
  const node = el("ui-select", { label: w.t("scannersPane"), value: ui.scope, options }, [], { change: (e) => ui.select(e.value) });
  const value = new LiveProp(node, "value");
  return { node, update: (scope) => value.set(scope) };
}

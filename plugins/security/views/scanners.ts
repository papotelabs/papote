// The Security tab's list of scanners (wiki: Security plugin › The tab), drawn as Papote's
// Settings › Plugins list is: one compact row each, its name, its state and the count of its open
// findings, with an All scanners row on top and one for the built-in leak checks. Selecting a row
// filters the right side to it. Also each scanner's state badge and its actions, which the right
// side's head shows for the selected scanner.

import { LiveProp, el, type Child, type Drawn, type ElementNode, type StatusState } from "@papote/plugin/view";
import { ALL, BUILTIN, isActive, type ChecksState, type ScanState } from "./model.ts";
import { SETTINGS, type Ui } from "./parts.ts";
import type { SecurityWords } from "./strings.ts";

/** A scanner's state as a badge on the shared vocabulary, in the locale's words. */
export function stateBadge(w: SecurityWords, scan: ScanState): ElementNode {
  const [label, state]: [string, StatusState] = (() => {
    switch (scan.state) {
      case "running":
        return [w.t("stateRunning"), "running"];
      case "queued":
        return [w.t("stateQueued"), "running"];
      case "done":
        return scan.fresh ? [w.t("stateOk"), "succeeded"] : [w.t("stateOutOfDate"), "warning"];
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
  })();
  return el("ui-status", { state }, [label]);
}

/** The built-in checks' state as a badge. */
export function checksBadge(w: SecurityWords, checks: ChecksState): ElementNode {
  const [label, state]: [string, StatusState] = (() => {
    switch (checks.state) {
      case "running":
        return [w.t("stateRunning"), "running"];
      case "failed":
        return [w.t("stateFailed"), "failed"];
      case "interrupted":
        return [w.t("stateInterrupted"), "warning"];
      case "notRun":
        return [w.t("stateNotRun"), "idle"];
      default:
        return [w.t("stateOk"), "succeeded"];
    }
  })();
  return el("ui-status", { state }, [label]);
}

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

/** A scanner's actions: Stop while it runs, Run (again) when it is on, the way to turn it on when off. */
export function scannerActions(ui: Ui, scan: ScanState): Child[] {
  const { w } = ui;
  if (isActive(scan)) return [stopButton(ui, scan)];
  if (scan.on) return [runButton(ui, scan)];
  return [
    scan.id === "trufflehog"
      ? el("ui-button", { size: "small", emphasis: "low" }, [w.t("turnOn")], { press: () => ui.askConsent() })
      : el("ui-link", { href: SETTINGS }, [w.t("turnOn")]),
  ];
}

/** What the list shows: the states, and the open findings by what found them. */
export interface ListData {
  scans: ScanState[];
  checks: ChecksState | null;
  counts: ReadonlyMap<string, number>;
}

function countBadge(w: SecurityWords, count: number): ElementNode {
  return el("ui-badge", { tone: count > 0 ? "warning" : "neutral" }, [w.plural("openFindings", count)]);
}

/** A scanner's row: its count only once it has a result to count. */
function scanItem(w: SecurityWords, scan: ScanState, count: number): ElementNode {
  const parts: Child[] = [stateBadge(w, scan)];
  if (count > 0 || scan.state === "done") parts.push(countBadge(w, count));
  return el("ui-list-item", { key: scan.id, label: scan.label, dim: !scan.on }, parts);
}

/**
 * The list, built when the states or the findings change and kept while only the selection does,
 * so the row the person moved to keeps the keyboard focus; `update` sets the selected row.
 */
export function scannerList(ui: Ui, data: ListData): Drawn<string> {
  const { w } = ui;
  const count = (source: string): number => data.counts.get(source) ?? 0;
  const rows: ElementNode[] = [el("ui-list-item", { key: ALL, label: w.t("allScanners") }, [countBadge(w, count(ALL))])];
  if (data.checks) {
    const parts: Child[] = [checksBadge(w, data.checks)];
    if (data.checks.state !== "notRun" || count(BUILTIN) > 0) parts.push(countBadge(w, count(BUILTIN)));
    rows.push(el("ui-list-item", { key: BUILTIN, label: w.t("leakChecks") }, parts));
  }
  for (const scan of data.scans) rows.push(scanItem(w, scan, count(scan.id)));
  const node = el("ui-item-list", { label: w.t("scannersPane"), density: "compact", selected: [] }, rows, {
    select: (e) => {
      if (e.key) ui.select(e.key);
    },
  });
  const selected = new LiveProp(node, "selected");
  return { node, update: (scope) => selected.set([scope]) };
}

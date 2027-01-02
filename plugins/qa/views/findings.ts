// The findings part of the tab: the filters (chips by kind and severity, a state select, the Show
// ignored switch) and the table, with Fix (a new finding), Ignore or Restore on each row.

import { el, type WireElement } from "@papote/plugin/view";
import type { Finding, FindingKind, FindingState, Severity } from "../shared/types.ts";
import type { Filters } from "./model.ts";
import { fixingLink, kindBadge, kindWord, severityBadge, severityWord, stateBadge, stateWord } from "./parts.ts";
import type { Strings } from "./strings.ts";

const KINDS: readonly FindingKind[] = ["bug", "spec", "ui"];
const SEVERITIES: readonly Severity[] = ["high", "medium", "low"];
const STATES: readonly FindingState[] = ["new", "fixing", "fixed"];

/** What the filters and the rows ask of the tab. */
export interface FindingsActions {
  toggleKind(kind: FindingKind): void;
  toggleSeverity(severity: Severity): void;
  setState(state: FindingState | "all"): void;
  setShowIgnored(show: boolean): void;
  select(id: string): void;
  fix(finding: Finding): void;
  ignore(finding: Finding): void;
  restore(finding: Finding): void;
}

/** The filter bar. `ignored` is how many findings are ignored, for the switch's label. */
export function filterBar(s: Strings, f: Filters, ignored: number, a: FindingsActions): WireElement {
  const stateOptions = [{ value: "all", label: s.t("stateAll") }, ...STATES.map((st) => ({ value: st, label: stateWord(s, st) }))];
  return el("ui-row", { gap: 2, wrap: true, align: "center" }, [
    ...KINDS.map((kind) => el("ui-chip", { label: kindWord(s, kind), selected: f.kinds.has(kind) }, [], { press: () => a.toggleKind(kind) })),
    ...SEVERITIES.map((sev) => el("ui-chip", { label: severityWord(s, sev), selected: f.severities.has(sev) }, [], { press: () => a.toggleSeverity(sev) })),
    el("ui-select", { label: s.t("filterState"), value: f.state, options: stateOptions }, [], {
      change: ({ value }) => a.setState(value === "all" || STATES.some((st) => st === value) ? (value as FindingState | "all") : "all"),
    }),
    el("ui-switch", { label: s.t("showIgnored", { count: ignored }), checked: f.showIgnored }, [], { change: ({ checked }) => a.setShowIgnored(checked) }),
  ]);
}

function row(s: Strings, finding: Finding, a: FindingsActions): WireElement {
  const fixing = fixingLink(s, finding);
  const second = finding.state === "ignored"
    ? el("ui-icon-button", { icon: "undo-2", label: s.t("restoreRow", { title: finding.title }) }, [], { press: () => a.restore(finding) })
    : el("ui-icon-button", { icon: "eye-off", label: s.t("ignoreRow", { title: finding.title }) }, [], { press: () => a.ignore(finding) });
  const actions = el("ui-row", { gap: 1 }, [
    ...(finding.state === "new" ? [el("ui-icon-button", { icon: "wrench", label: s.t("fixRow", { title: finding.title }) }, [], { press: () => a.fix(finding) })] : []),
    second,
  ]);
  return el("ui-table-row", { key: finding.id }, [
    fixing ? el("ui-stack", { gap: 0 }, [el("ui-text", {}, [finding.title]), fixing]) : finding.title,
    kindBadge(s, finding.kind),
    severityBadge(s, finding.severity),
    stateBadge(s, finding.state),
    actions,
  ]);
}

/** The findings table, `selected` highlighted; an empty line when `findings` is empty. */
export function findingsTable(s: Strings, findings: readonly Finding[], selected: string | null, a: FindingsActions): WireElement {
  if (findings.length === 0) return el("ui-text", { size: "small", emphasis: "low" }, [s.t("noMatch")]);
  return el("ui-table", {
    label: s.t("findings"),
    selectable: true,
    keep: "findings.table",
    ...(selected ? { selected } : {}),
    columns: [
      { label: s.t("colTitle") },
      { label: s.t("colKind"), hideBelow: "regular" },
      { label: s.t("colSeverity") },
      { label: s.t("colState"), hideBelow: "regular" },
      { label: s.t("colActions"), align: "end" },
    ],
  }, findings.map((f) => row(s, f, a)), { select: ({ key }) => a.select(key) });
}

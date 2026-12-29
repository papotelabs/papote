// A scenario's results: one panel per run, newest first, with its status, start time, duration, cost,
// the link to its conversation, what the agent said, and the findings of that run with their
// actions (Fix, Mark fixed, Ignore, Restore) and their evidence; then the known problems the run met
// again (found by an earlier run), marked as already known.

import { el, type WireElement } from "@papote/plugin/view";
import type { Finding, RunRow } from "../shared/types.ts";
import type { DetailActions } from "./detail.ts";
import { evidenceView } from "./evidence.ts";
import { conversationLink, costText, durationText, resultOf } from "./model.ts";
import { fixingLink, kindBadge, resultBadge, severityBadge, stateBadge } from "./parts.ts";
import type { Strings } from "./strings.ts";

function actionButtons(s: Strings, finding: Finding, a: DetailActions): WireElement[] {
  if (finding.state === "ignored") {
    return [el("ui-button", { size: "small", icon: "undo-2" }, [s.t("restore")], { press: () => a.restore(finding) })];
  }
  return [
    ...(finding.state === "new" ? [el("ui-button", { size: "small", tone: "primary", icon: "wrench" }, [s.t("fix")], { press: () => a.fix(finding) })] : []),
    ...(finding.state === "fixing" ? [el("ui-button", { size: "small", tone: "primary", icon: "check" }, [s.t("markFixed")], { press: () => a.markFixed(finding) })] : []),
    el("ui-button", { size: "small", emphasis: "low", icon: "eye-off" }, [s.t("ignore")], { press: () => a.ignore(finding) }),
  ];
}

/** One finding of a run: its title and badges (`known`: found by an earlier run, met again by this one), what happened, its evidence, and its actions. */
export function runFinding(s: Strings, finding: Finding, a: DetailActions, known = false): WireElement {
  const fixing = fixingLink(s, finding);
  return el("ui-stack", { gap: 2 }, [
    el("ui-row", { gap: 2, wrap: true, align: "center", justify: "between" }, [
      el("ui-row", { gap: 2, wrap: true, align: "center" }, [
        severityBadge(s, finding.severity),
        kindBadge(s, finding.kind),
        stateBadge(s, finding.state),
        ...(known ? [el("ui-badge", { icon: "clock" }, [s.t("knownBadge")])] : []),
        el("ui-text", { emphasis: "high" }, [finding.title]),
      ]),
      el("ui-row", { gap: 1 }, actionButtons(s, finding, a)),
    ]),
    ...(fixing ? [fixing] : []),
    el("ui-text", { size: "small" }, [finding.actual]),
    ...finding.evidence.map((item) => evidenceView(s, item)),
  ]);
}

/** The facts line of a run: status, start, duration (or time so far), cost; and its conversation's link. */
function runHead(s: Strings, run: RunRow): WireElement {
  const live = run.state === "pending" || run.state === "running";
  const facts: WireElement[] = [
    resultBadge(s, resultOf(run)),
    el("ui-time", { at: run.startedAt }, []),
    ...(run.state === "pending" ? [el("ui-text", { size: "small", emphasis: "low" }, [s.t("runStarting")])] : []),
    ...(live
      ? [el("ui-time", { at: run.startedAt, mode: "duration" }, [])]
      : run.endedAt !== undefined ? [el("ui-text", { size: "small" }, [durationText(run.endedAt - run.startedAt)])] : []),
    ...(run.costMicros !== undefined ? [el("ui-text", { size: "small" }, [costText(run.costMicros, s.locale)])] : []),
  ];
  return el("ui-row", { gap: 2, wrap: true, align: "center", justify: "between" }, [
    el("ui-row", { gap: 2, wrap: true, align: "center" }, facts),
    ...(run.conversation ? [el("ui-link", { href: conversationLink(run.conversation.id) }, [s.t("openConversation")])] : []),
  ]);
}

/** What a run's panel lists: its own findings, the known ones it met again that are still listed, and how many of those are gone. */
export interface RunFindings {
  own: readonly Finding[];
  known: readonly Finding[];
  missing: number;
}

/** The findings of `run` among `findings`: its own, then the known ones it met again (`knownFindingIds`), in that order. */
export function findingsOfRun(run: RunRow, findings: readonly Finding[]): RunFindings {
  const own = findings.filter((f) => f.runId === run.id);
  const known = (run.knownFindingIds ?? []).flatMap((id) => findings.filter((f) => f.id === id && f.runId !== run.id));
  return { own, known, missing: Math.max(0, run.knownCount - known.length) };
}

const lowText = (text: string): WireElement => el("ui-text", { size: "small", emphasis: "low" }, [text]);

/** One run's panel: its own findings, then the known ones it met again, each marked so. */
export function runPanel(s: Strings, run: RunRow, f: RunFindings, a: DetailActions): WireElement {
  const said = run.summary ?? run.note;
  const listed = [...f.own.map((x) => runFinding(s, x, a)), ...f.known.map((x) => runFinding(s, x, a, true))];
  const none = listed.length === 0 && f.missing === 0 && run.state === "done";
  return el("ui-panel", { label: s.t("runOf") }, [
    el("ui-stack", { gap: 3, pad: 3 }, [
      runHead(s, run),
      ...(said ? [el("ui-text", run.summary ? {} : { emphasis: "low" }, [said])] : []),
      ...listed.flatMap((item) => [el("ui-divider", {}, []), item]),
      ...(f.missing > 0 ? [lowText(s.plural("knownMissing", f.missing))] : []),
      ...(none ? [lowText(s.t("runFindingsNone"))] : []),
    ]),
  ]);
}

/** The results section: a heading and the runs' panels, or a line when the scenario never ran. */
export function resultsView(s: Strings, runs: readonly RunRow[], findings: readonly Finding[], a: DetailActions): WireElement[] {
  const head = el("ui-heading", { level: 3 }, [s.t("results")]);
  if (runs.length === 0) return [head, lowText(s.t("noResults"))];
  return [head, ...runs.map((run) => runPanel(s, run, findingsOfRun(run, findings), a))];
}

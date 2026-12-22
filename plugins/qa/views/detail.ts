// The detail of the selected finding: its evidence first, then what was expected (with the spec
// page named and linked), what happened, the steps, and the actions: Fix for a new finding, Mark fixed
// for one being fixed. Copy steps is the toolkit's `ui-copy-button` (the shell writes the clipboard; the
// plugin's grant `host: ["clipboard.write"]` lets it).

import { el, type WireElement } from "@papote/plugin/view";
import type { Evidence, Finding, Run } from "../shared/types.ts";
import { specLink, stepsText } from "./model.ts";
import { fixingLink, kindBadge, severityBadge, stateBadge } from "./parts.ts";
import type { Key, Strings } from "./strings.ts";

const EVIDENCE_KEY = { screenshot: "evidenceKind_screenshot", video: "evidenceKind_video", log: "evidenceKind_log" } as const satisfies Record<Evidence["kind"], Key>;

/** What the detail's buttons do. */
export interface DetailActions {
  fix(finding: Finding): void;
  markFixed(finding: Finding): void;
  ignore(finding: Finding): void;
  restore(finding: Finding): void;
}

function evidenceItem(s: Strings, item: Evidence): WireElement {
  const head = el("ui-row", { gap: 2, wrap: true, align: "center" }, [
    el("ui-badge", {}, [s.t(EVIDENCE_KEY[item.kind])]),
    ...(item.caption ? [el("ui-text", {}, [item.caption])] : []),
    ...(item.path ? [el("ui-code", {}, [item.path])] : []),
  ]);
  if (item.kind !== "log" || !item.text) return head;
  return el("ui-stack", { gap: 1 }, [head, el("ui-code-block", { text: item.text, label: item.caption ?? s.t("evidenceKind_log"), wrap: true, copyLabel: s.t("copy") })]);
}

function section(title: string, body: WireElement[]): WireElement {
  return el("ui-stack", { gap: 1 }, [el("ui-heading", { level: 4 }, [title]), ...body]);
}

function actionRow(s: Strings, finding: Finding, actions: DetailActions): WireElement {
  const buttons: WireElement[] = [];
  if (finding.state === "ignored") {
    buttons.push(el("ui-button", { icon: "undo-2" }, [s.t("restore")], { press: () => actions.restore(finding) }));
  } else {
    if (finding.state === "new") buttons.push(el("ui-button", { tone: "primary", icon: "wrench" }, [s.t("fix")], { press: () => actions.fix(finding) }));
    if (finding.state === "fixing") buttons.push(el("ui-button", { tone: "primary", icon: "check" }, [s.t("markFixed")], { press: () => actions.markFixed(finding) }));
    buttons.push(el("ui-button", { icon: "eye-off" }, [s.t("ignore")], { press: () => actions.ignore(finding) }));
  }
  if (finding.steps.length > 0) {
    buttons.push(el("ui-copy-button", { text: stepsText(finding.steps), label: s.t("copySteps"), copyLabel: s.t("copySteps"), copiedLabel: s.t("copiedSteps") }));
  }
  if (finding.specPage) buttons.push(el("ui-link", { href: specLink(finding.specPage) }, [s.t("openSpec")]));
  return el("ui-row", { gap: 2, wrap: true, align: "center" }, buttons);
}

/** "Fixed in run <date>" for a finding a run rechecked; null for another. */
function fixedLine(s: Strings, finding: Finding, runs: readonly Run[]): WireElement | null {
  if (finding.state !== "fixed" || finding.fixedInRun === undefined) return null;
  const run = runs.find((r) => r.id === finding.fixedInRun);
  return el("ui-row", { gap: 1, align: "center" }, [
    el("ui-text", { size: "small" }, [s.t("fixedInRun")]),
    run ? el("ui-time", { at: run.startedAt }, []) : el("ui-text", { size: "small" }, [finding.fixedInRun]),
  ]);
}

/** The detail of `finding`; `runs` name the run that fixed it. */
export function detailView(s: Strings, finding: Finding, actions: DetailActions, runs: readonly Run[] = []): WireElement {
  const fixing = fixingLink(s, finding);
  const fixed = fixedLine(s, finding, runs);
  return el("ui-panel", { label: s.t("detail") }, [
    el("ui-stack", { gap: 3, pad: 3 }, [
      el("ui-heading", { level: 3 }, [finding.title]),
      el("ui-row", { gap: 2, wrap: true }, [kindBadge(s, finding.kind), severityBadge(s, finding.severity), stateBadge(s, finding.state)]),
      ...(fixing ? [fixing] : []),
      ...(fixed ? [fixed] : []),
      section(s.t("evidence"), finding.evidence.length > 0 ? finding.evidence.map((e) => evidenceItem(s, e)) : [el("ui-text", { size: "small", emphasis: "low" }, [s.t("noEvidence")])]),
      section(s.t("expected"), [
        el("ui-text", {}, [finding.expected]),
        ...(finding.specPage ? [el("ui-text", { size: "small", emphasis: "low" }, [s.t("specPage", { page: finding.specPage })])] : []),
      ]),
      section(s.t("actual"), [el("ui-text", {}, [finding.actual])]),
      ...(finding.steps.length > 0 ? [section(s.t("steps"), finding.steps.map((step, i) => el("ui-text", {}, [`${i + 1}. ${step}`])))] : []),
      actionRow(s, finding, actions),
    ]),
  ]);
}

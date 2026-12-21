// The Security plugin's Dashboard panel (`dashboard.panel` `findings`, `security.findings`): the
// open findings (not marked safe) counted by section with the worst severity in each, and the
// scanners that are on but have not looked at the repository as it is now (not run, running, out of
// date, failed), with the leak checks when they have not read it. With no open finding it says "No
// open findings" only once the leak checks have read the repository; before, a neutral state says
// why (not run yet, running, failed, cut short) and what to do. Each section opens the Security
// tab (it has no section in its address); with every scanner off it says so and links the
// plugin's settings. Bundled into dist/views/panel/findings.js; the Dashboard hosts it in a worker
// and draws its frame and title.
//
// It reads only `summary`, which answers counts and states from what the last scans kept: it never
// starts the checks or a scanner, never reads the history, and never gets a finding, so no path
// and no value. It reads again when shown after being hidden (the poller), on the plugin's own
// view event `findings.changed` (a scanner, the checks or the image changed state, a scan ran, a
// mark was made or taken back, a setting changed), and every 10 minutes while shown as a net.
// Never two reads at once; it draws only when what it shows changed.

import {
  ROOT_ID, ask, el, insert, onDispose, onEnvironmentChange, onInit, onViewEvent, poller, remove, send,
  type ElementNode, type Outcome,
} from "@papote/plugin/view";
import { anyOn, asSummary, checksLine, notLooked, securityLink, settingsLink, severityTone, totalOpen, type SectionCount, type Summary } from "./model.ts";
import { panelWords, type PanelKey, type PanelWords } from "./strings.ts";

/** The net under the events: how long between two reads while shown. */
const READ_MS = 10 * 60_000;
/** The view event the backend sends when what the panel shows may have changed (backend/src/panel.rs). */
const EVENT = "findings.changed";

let w: PanelWords = panelWords("en");
let size = "regular";
let value: Summary | null = null;
let problem: string | null = null;
let started = false;
let drawn: string | null = null;

function sectionRow(s: SectionCount): ElementNode {
  const parts: ElementNode[] = [el("ui-link", { href: securityLink() }, [w.t(s.section)])];
  if (s.open > 0) parts.push(el("ui-badge", { tone: s.severity === null ? "neutral" : severityTone(s.severity) }, [w.plural("open", s.open)]));
  if (s.open > 0 && s.severity !== null) parts.push(el("ui-badge", { tone: severityTone(s.severity), mark: true }, [w.t(s.severity)]));
  return el("ui-list-item", { key: s.section, icon: "shield", dim: s.open === 0 }, parts);
}

/** Why nothing was found while the leak checks have not read the repository: a title and what to do. */
const UNCHECKED: Record<Exclude<Summary["checks"], "done">, { title: PanelKey; text: PanelKey }> = {
  notRun: { title: "notRunTitle", text: "notRunText" },
  running: { title: "runningTitle", text: "runningText" },
  failed: { title: "failedTitle", text: "failedText" },
  interrupted: { title: "interruptedTitle", text: "interruptedText" },
};

function findingsPart(summary: Summary): ElementNode[] {
  if (totalOpen(summary) === 0) {
    // "No open findings" reassures only once the leak checks have read the repository; before
    // that nothing was looked at, and the panel says why, neutrally.
    if (summary.checks === "done") return [el("ui-empty", { title: w.t("noOpenTitle"), text: w.t("noOpenText"), icon: "shield-check" })];
    const why = UNCHECKED[summary.checks];
    return [el("ui-empty", { title: w.t(why.title), text: w.t(why.text), icon: "shield" })];
  }
  const part: ElementNode[] = [el("ui-item-list", { label: w.t("sectionsLabel") }, summary.sections.map(sectionRow))];
  if (summary.truncated) part.push(el("ui-text", { size: "small", emphasis: "low" }, [w.t("truncated")]));
  return part;
}

function scannersPart(summary: Summary): ElementNode[] {
  const part: ElementNode[] = [];
  if (summary.image === "building") part.push(el("ui-status", { state: "running" }, [w.t("imageBuilding")]));
  else if (summary.image === "failed") part.push(el("ui-status", { state: "failed" }, [w.t("imageFailed")]));
  const on = anyOn(summary);
  const checks = checksLine(summary);
  const lines = [
    ...(checks ? [{ id: "checks", label: w.t("checks"), ...checks }] : []),
    ...(on ? notLooked(summary) : []),
  ];
  if (lines.length > 0) {
    part.push(
      el("ui-text", { size: "small", emphasis: "low" }, [w.t("notLookedTitle")]),
      el("ui-item-list", { label: w.t("notLookedLabel") }, lines.map((l) => el("ui-list-item", { key: l.id, label: l.label, icon: "scan" }, [el("ui-status", { state: l.state }, [w.t(l.word)])]))),
    );
  } else if (on) part.push(el("ui-text", { size: "small", emphasis: "low" }, [w.t("allLooked")]));
  if (!on) {
    part.push(
      el("ui-stack", { gap: 1 }, [
        el("ui-text", { tone: "warning" }, [w.t("allOffTitle")]),
        el("ui-row", { gap: 2, wrap: true }, [el("ui-text", { size: "small", emphasis: "low" }, [w.t("allOffText")]), el("ui-link", { href: settingsLink() }, [w.t("turnOn")])]),
      ]),
    );
  }
  return part;
}

function body(): ElementNode {
  if (problem !== null) return el("ui-error-state", { title: w.t("problem", { reason: problem }), retryLabel: w.t("tryAgain") }, [], { retry: () => { poll.refresh(); } });
  if (value === null) return el("ui-empty", { title: w.t("loading") }, [el("ui-spinner", {})]);
  return el("ui-stack", { gap: 2 }, [
    ...findingsPart(value),
    ...scannersPart(value),
    el("ui-row", { gap: 2, justify: "end" }, [el("ui-link", { href: securityLink() }, [w.t("openSecurity")])]),
  ]);
}

function draw(): void {
  if (!started) return;
  const sig = JSON.stringify([w.locale, size, problem, value]);
  if (sig === drawn) return;
  const records = drawn === null ? [] : [remove(ROOT_ID, 0)];
  drawn = sig;
  records.push(insert(ROOT_ID, 0, body()));
  send(...records);
}

function read(): Promise<Outcome<Summary>> {
  return ask("summary", {}, asSummary, w.t("unreadable"));
}

const poll = poller<Outcome<Summary>>({
  read,
  onAnswer: (outcome) => {
    if (outcome.ok) {
      value = outcome.value;
      problem = null;
    } else problem = outcome.reason;
    draw();
  },
  everyMs: READ_MS,
});

onInit((_context, init) => {
  w = panelWords(init.locale);
  size = init.size;
  started = true;
  draw();
  poll.start();
});

onEnvironmentChange((environment) => {
  w = panelWords(environment.locale);
  size = environment.size;
  draw();
});

onViewEvent(EVENT, () => {
  poll.refresh();
});

onDispose(() => {
  poll.stop();
});

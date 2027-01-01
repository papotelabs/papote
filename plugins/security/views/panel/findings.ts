// The Security plugin's Dashboard panel (`dashboard.panel` `findings`, `security.findings`): the
// open findings (not marked safe) counted by section with the worst severity in each, and the
// scanners that are on but have not looked at the repository as it is now (not run, running, out of
// date, failed), with the leak checks when they have not read it. With no open finding it says "No
// open findings" only once the leak checks and every scanner that is on have read the repository
// as it is now (`allRead`, the tab's rule); before, a neutral state says why (not run yet,
// running, failed, cut short, some scanners not looked) and what to do. Each section opens the Security
// tab on that section (`?section=`, its address); with every scanner off it says so and links the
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
  ROOT_ID, ReadTeller, ask, el, insert, onDispose, onEnvironmentChange, onInit, onViewEvent, poller, remove, send,
  type ElementNode, type Outcome,
} from "@papote/plugin/view";
import { TOAST, panelTellers } from "../failures.ts";
import { allRead, anyOn, asSummary, checksLine, notLooked, securityLink, settingsLink, severityTone, totalOpen, type SectionCount, type Summary } from "./model.ts";
import { panelWords, type PanelKey, type PanelWords } from "./strings.ts";

/** The net under the events: how long between two reads while shown. */
const READ_MS = 10 * 60_000;
/** The view event the backend sends when what the panel shows may have changed (backend/src/panel.rs). */
const EVENT = "findings.changed";

let w: PanelWords = panelWords("en");
let size = "regular";
let value: Summary | null = null;
/** Whether the last read failed: told in a toast (failures.ts), drawn only while there is nothing to show. */
let failed = false;
/**
 * Whether the person asked for a read (Retry) that has not started yet: the next read takes it
 * when it starts, so a read already under way (an automatic one) never consumes it.
 */
let queued = false;
const reads = new ReadTeller(TOAST.panel);
let started = false;
let drawn: string | null = null;
function sectionRow(s: SectionCount): ElementNode {
  const parts: ElementNode[] = [el("ui-link", { href: securityLink(s.section) }, [w.t(s.section)])];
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
  outOfDate: { title: "checksOutOfDateTitle", text: "checksOutOfDateText" },
};

/** Whether nothing is open because not everything was checked: the leak checks, or a scanner that is on, have not read the repository as it is now. */
const unchecked = (summary: Summary): boolean => totalOpen(summary) === 0 && !allRead(summary);

const openSecurity = (quiet: boolean): ElementNode => el("ui-link", { href: securityLink(), ...(quiet ? { emphasis: "low" as const } : {}) }, [w.t("openSecurity")]);

function findingsPart(summary: Summary): ElementNode[] {
  if (totalOpen(summary) === 0) {
    // "No open findings" reassures only once the leak checks and every scanner that is on have
    // read the repository as it is now; before, the panel says why, neutrally, with the one way
    // on: the tab. The scanners that have not looked are listed under it.
    if (allRead(summary)) return [el("ui-empty", { title: w.t("noOpenTitle"), text: w.t("noOpenText"), icon: "shield-check" })];
    const why = summary.checks === "done" ? { title: "notAllLookedTitle" as const, text: "notAllLookedText" as const } : UNCHECKED[summary.checks];
    return [el("ui-empty", { title: w.t(why.title), text: w.t(why.text), icon: "shield" }, [openSecurity(false)])];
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

/** Reads again because the person asked (Retry): a failure is then told again. */
function retry(): void {
  queued = true;
  poll.refresh();
}

function body(): ElementNode {
  if (value === null) {
    if (failed) return panelTellers.notLoaded(w, "notLoaded", retry);
    return el("ui-empty", { title: w.t("loading") }, [el("ui-spinner", { label: w.t("loading") })]);
  }
  // The footer's quiet link, unless the empty state above already carries the way to the tab.
  const footer = unchecked(value) ? [] : [el("ui-row", { gap: 2, justify: "end" }, [openSecurity(true)])];
  return el("ui-stack", { gap: 2 }, [...findingsPart(value), ...scannersPart(value), ...footer]);
}

function draw(): void {
  if (!started) return;
  const sig = JSON.stringify([w.locale, size, failed, value]);
  if (sig === drawn) return;
  const records = drawn === null ? [] : [remove(ROOT_ID, 0)];
  drawn = sig;
  records.push(insert(ROOT_ID, 0, body()));
  send(...records);
}

/** A read's answer, and whether the person asked for that read: its failure is then told again. */
interface Read {
  outcome: Outcome<Summary>;
  asked: boolean;
}

/** Reads `summary`, taking the person's request when one waits: it belongs to this read alone. */
async function read(): Promise<Read> {
  const asked = queued;
  queued = false;
  return { outcome: await ask("summary", {}, asSummary, w.t("unreadable")), asked };
}

const poll = poller<Read>({
  read,
  // A failure is a toast with the backend's words and Retry, told once (not at each event); what
  // was read before stays, and with nothing to show the panel says "Findings not loaded".
  onAnswer: ({ outcome, asked }) => {
    if (outcome.ok) value = outcome.value;
    failed = !outcome.ok;
    reads.end(outcome.ok ? null : w.t("problem", { reason: outcome.reason }), asked, panelTellers.again(w, retry));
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

// What the Security tab says where it may not claim a zero (wiki: Security plugin › The tab): the
// findings' empty state (nothing found, no scanner on for the section, or the repository was not
// checked, with why and the way to read it), and the words naming what has not read the repository
// as it is now. Whether a zero may be claimed is `coverage` (model.ts), the one rule of every place.

import { el, type Child, type ElementNode } from "@papote/plugin/view";
import { ALL, BUILTIN, SECTIONS, coverage, type Answer, type Unread, type UnreadState } from "./model.ts";
import { SETTINGS, type Ui } from "./parts.ts";
import { scannerActions } from "./scanners.ts";
import type { Key, SecurityWords } from "./strings.ts";

const STATE_WORD: Record<UnreadState, Key> = {
  running: "stateRunning",
  queued: "stateQueued",
  interrupted: "stateInterrupted",
  failed: "stateFailed",
  stopped: "stateStopped",
  unavailable: "stateUnavailable",
  notRun: "stateNotRun",
  outOfDate: "stateOutOfDate",
  off: "stateOff",
};

const WHY: Record<Exclude<UnreadState, "running">, Key> = {
  queued: "whyQueued",
  interrupted: "whyInterrupted",
  failed: "whyFailed",
  stopped: "whyStopped",
  unavailable: "whyUnavailable",
  notRun: "whyNotRun",
  outOfDate: "whyOutOfDate",
  off: "whyOff",
};

/** A source by name: the leak checks, or a scanner's label. */
function nameOf(w: SecurityWords, answer: Answer, id: string): string {
  return id === BUILTIN ? w.t("sourceBuiltin") : (answer.scans.find((s) => s.id === id)?.label ?? id);
}

/** What has not read the repository as it is now, each with its state: "the leak checks (running), Gitleaks (not run)". */
export function unreadList(w: SecurityWords, answer: Answer, unread: Unread[]): string {
  return unread.map((u) => w.t("sourceState", { source: nameOf(w, answer, u.id), state: w.t(STATE_WORD[u.state]) })).join(", ");
}

/** Why one source has not read the repository, in a sentence that says nothing here means it is clean. */
function whyOne(w: SecurityWords, answer: Answer, unread: Unread): string {
  const source = nameOf(w, answer, unread.id);
  if (unread.state !== "running") return w.t(WHY[unread.state], { source });
  if (unread.id !== BUILTIN) return w.t("whyRunning", { source });
  if (answer.checks.reading === "history") return w.t("whyHistory");
  return w.t(answer.checks.finishedAt === undefined ? "whyFirst" : "whyAgain", { source });
}

/** The way to read what has not: a spinner while it reads, else Scan again for the leak checks, or the selected scanner's own action. */
function wayOn(ui: Ui, answer: Answer, unread: Unread[]): Child[] {
  const { w } = ui;
  if (unread.some((u) => u.state === "running" || u.state === "queued")) return [el("ui-spinner", { label: w.t("readingRepository") })];
  if (unread.some((u) => u.id === BUILTIN)) {
    return [el("ui-button", { size: "small", emphasis: "high", disabled: ui.loading }, [w.t("scanAgain")], { press: () => ui.scanAgain() })];
  }
  const scan = ui.scope === ALL ? undefined : answer.scans.find((s) => s.id === ui.scope);
  return scan ? scannerActions(ui, scan) : [];
}

/** The findings' place when it lists none: "Nothing found here" only once a zero may be claimed. */
export function emptyState(ui: Ui, answer: Answer): ElementNode {
  const { w } = ui;
  const got = coverage(answer, ui.scope, ui.scope === ALL ? ui.section : undefined);
  if (got.read) return el("ui-empty", { title: w.t("emptyTitle"), text: w.t("emptyText"), icon: "shield" });
  if (got.noneOn) {
    const section = SECTIONS.find((s) => s.key === ui.section)?.label ?? "secrets";
    return el("ui-empty", { title: w.t("noneOnTitle", { section: w.t(section) }), text: w.t("noneOnText"), icon: "shield" }, [
      el("ui-link", { href: SETTINGS }, [w.t("turnScannersOn")]),
    ]);
  }
  const [only] = got.unread;
  const text = got.unread.length === 1 && only ? whyOne(w, answer, only) : w.t("notCheckedMany", { list: unreadList(w, answer, got.unread) });
  return el("ui-empty", { title: w.t("notCheckedTitle"), text, icon: "shield" }, wayOn(ui, answer, got.unread));
}

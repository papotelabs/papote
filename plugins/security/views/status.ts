// The top of the Security tab's right side (wiki: Security plugin › The tab): what the selected
// row of the list (All scanners, the leak checks or one scanner) says about itself. Its head (name,
// state, actions), what runs now, its errors and warnings as callouts (each naming its scanner
// under All scanners, where a result that needs only a new run is one short line), and its notes. The findings follow, drawn apart (tab.ts) so a poll of the
// states never draws them again.

import { el, type Child, type ElementNode } from "@papote/plugin/view";
import { ALL, BUILTIN, coverage, groupNotes, isActive, offAndEmpty, openCounts, sectionOf, splitNotes, summaryOf, type Answer, type ChecksState, type ImageState, type NoteLine, type ScanState } from "./model.ts";
import { FAILURE_MENU, failureFacts } from "./failure.ts";
import type { Ui } from "./parts.ts";
import { checksBadge, runButton, scannerActions, stateBadge, stopButton } from "./scanners.ts";
import { timeOf, type SecurityWords } from "./strings.ts";
import { unreadList } from "./unchecked.ts";

/** How many notes not a scanner's show before "Show N more". */
const NOTES_VISIBLE = 2;

/** A callout: `message` cut to its first sentence, the whole of it behind Details when longer. */
function callout(w: SecurityWords, tone: "danger" | "warning", title: string | undefined, message: string, actions: Child[] = []): ElementNode {
  const summary = summaryOf(message);
  const details = message.trim() !== summary ? message : undefined;
  return el("ui-callout", { tone, ...(title ? { title } : {}), ...(details ? { details, detailsLabel: w.t("showDetails"), hideDetailsLabel: w.t("hideDetails") } : {}) }, [summary, ...actions]);
}

/** What a scanner's head says under its name: its step while it runs, else what its state means. */
function scannerDetail(w: SecurityWords, scan: ScanState): string | undefined {
  if (scan.state === "running" && scan.step) return w.t("scannerNow", { says: scan.says ?? "", step: scan.step });
  return scan.says;
}

/** The head of the selected row: its name, its state and, for a scanner, its actions. */
function head(ui: Ui, answer: Answer | null): Child[] {
  const { w, scope } = ui;
  const heading = (text: string, more: Child[]): ElementNode => el("ui-row", { gap: 2, align: "center", wrap: true }, [el("ui-heading", { level: 3 }, [text]), ...more]);
  if (scope === ALL) return [heading(w.t("allScanners"), []), el("ui-text", { size: "small" }, [w.t("scannersOutro")])];
  const open = openCounts(answer?.findings ?? []).get(scope) ?? 0;
  if (scope === BUILTIN) return [heading(w.t("leakChecks"), answer ? [checksBadge(w, answer.checks, open)] : []), el("ui-text", { size: "small" }, [w.t("scannersIntro")])];
  const scan = answer?.scans.find((s) => s.id === scope);
  if (!scan) return [];
  // Off with nothing listed, the findings' place says so and carries the one way to turn it on.
  const actions = offAndEmpty(answer, scope) ? [] : scannerActions(ui, scan);
  const out: Child[] = [heading(scan.label, [stateBadge(w, scan, open), ...actions])];
  const detail = scannerDetail(w, scan);
  if (detail) out.push(el("ui-text", { size: "small" }, [detail]));
  if (scan.via === "docker") out.push(el("ui-text", { size: "small" }, [w.t("ranInDocker")]));
  return out;
}

/**
 * The built-in checks' progress: running (the repository, or the history once it was read), when
 * they were read, the history's progress; and, while they read again or after they failed, that
 * the findings shown are those of the earlier read. Their failures are callouts.
 */
function checksLines(w: SecurityWords, checks: ChecksState): Child[] {
  const out: Child[] = [];
  const small = (text: string): ElementNode => el("ui-text", { size: "small" }, [text]);
  const at = checks.finishedAt === undefined ? undefined : timeOf(checks.finishedAt, w.locale);
  const history = checks.state === "running" && checks.reading === "history";
  // A spinner draws its label: it is the line, never followed by the same words.
  if (history && at !== undefined) out.push(el("ui-spinner", { label: w.t("checksReadingHistory", { time: at }) }));
  else if (checks.state === "running") out.push(el("ui-spinner", { label: w.t("checksRunning") }));
  else if (checks.state === "notRun") out.push(small(w.t("checksNotRun")));
  else if (checks.state === "done" && at !== undefined) out.push(small(w.t("checksDone", { time: at })));
  const earlier = checks.state === "running" || checks.state === "failed" || checks.state === "outOfDate";
  if (at !== undefined && !history && earlier) out.push(small(w.t("earlierRead", { time: at })));
  if (checks.history) out.push(small(w.t("historyProgress", { read: checks.history.read, total: checks.history.total })));
  return out;
}

/** Under All scanners, with findings listed in the section: what has not read the repository as it is now, so the list is not taken for all. */
function notReadLine(ui: Ui, answer: Answer): Child[] {
  const listed = answer.findings.some((f) => sectionOf(f.kind) === ui.section && (ui.showSafe || !f.accepted));
  const got = coverage(answer, ALL, ui.section);
  if (!listed || got.read || got.unread.length === 0) return [];
  return [el("ui-text", { size: "small" }, [ui.w.t("notReadList", { list: unreadList(ui.w, answer, got.unread) })])];
}

/**
 * A problem to show: a `callout` (an error, or a warning with its words), or a `line` that needs
 * only a new run (out of date, cut short), drawn compactly under All scanners.
 */
interface Problem {
  kind: "callout" | "line";
  node: ElementNode;
}

/** A line that needs only a new run: the name, its state's badge and the button. */
function rerunLine(name: string, badge: ElementNode, button: ElementNode): Problem {
  return { kind: "line", node: el("ui-row", { gap: 2, align: "center", wrap: true }, [el("ui-text", { size: "small" }, [name]), badge, button]) };
}

/** The leak checks' failure as a callout; cut short or of an older commit, a callout too, but a line with Scan again under All scanners. */
function checksProblems(ui: Ui, checks: ChecksState): Problem[] {
  const { w } = ui;
  if (checks.state === "failed") return [{ kind: "callout", node: callout(w, "danger", undefined, w.t("checksFailed", { message: checks.message ?? "" })) }];
  if (checks.state !== "interrupted" && checks.state !== "outOfDate") return [];
  const says = checks.state === "interrupted" ? w.t("checksInterrupted") : w.t("checksOutOfDate");
  if (ui.scope !== ALL) return [{ kind: "callout", node: callout(w, "warning", undefined, says) }];
  const again = el("ui-button", { size: "small", emphasis: "low", disabled: ui.loading }, [w.t("scanAgain")], { press: () => ui.scanAgain() });
  return [rerunLine(w.t("leakChecks"), checksBadge(w, checks), again)];
}

/** The scanners image: its build under way, or why the last one failed. */
function imageLines(w: SecurityWords, image: ImageState): Child[] {
  if (image.state === "building") return [el("ui-spinner", { label: w.t("imageBuildingStep", { step: image.step ?? "" }).trim() })];
  return [callout(w, "danger", undefined, w.t("imageFailed", { message: image.message ?? w.t("imageFailedUnknown") }))];
}

/** Under All scanners, a line for each scanner that runs, with its Stop: the spinner's label is the line. */
function activity(ui: Ui, scan: ScanState): ElementNode {
  const text = ui.w.t("activityOf", { scanner: scan.label, text: scannerDetail(ui.w, scan) ?? "" }).trim();
  return el("ui-row", { gap: 2, align: "center", wrap: true }, [el("ui-spinner", { label: text }), stopButton(ui, scan)]);
}

/** Whether a scanner's result only needs a new run: out of date, or its run was cut. */
function needsRerun(scan: ScanState): boolean {
  return scan.on && !isActive(scan) && (scan.state === "interrupted" || (scan.state === "done" && scan.fresh === false));
}

/**
 * What went wrong with a scanner's last run, or why its result is not of the repository as it is:
 * a callout, or nothing. Under All scanners, a result that only needs a new run is a line instead.
 */
function scanProblem(ui: Ui, scan: ScanState): Problem | null {
  const { w } = ui;
  const all = ui.scope === ALL;
  if (all && needsRerun(scan)) return rerunLine(scan.label, stateBadge(w, scan), runButton(ui, scan, true));
  const found = ((): [string, "danger" | "warning", string] | null => {
    if (scan.state === "failed") return [w.t("problemFailed"), "danger", scan.message ?? scan.says ?? ""];
    if (scan.state === "interrupted") return [w.t("problemInterrupted"), "warning", scan.message ?? scan.says ?? ""];
    if (scan.state === "unavailable" && scan.on) return [w.t("problemUnavailable"), "warning", scan.message ?? scan.says ?? ""];
    if (scan.state === "done" && scan.fresh === false) return [w.t("problemOutOfDate"), "warning", w.t("outOfDateText")];
    return null;
  })();
  if (!found) return null;
  const [problem, tone, message] = found;
  const title = all ? w.t("problemOf", { scanner: scan.label, problem }) : problem;
  // Under All scanners the callout carries the run button the selected scanner's head would.
  const actions = all && scan.on && !isActive(scan) ? [runButton(ui, scan)] : [];
  const node = callout(w, tone, title, message, actions);
  // A failed run names the place `security.scan-failure`'s wand: "Fix this scan", a prepared conversation with security.operator.
  if (scan.state === "failed") return { kind: "callout", node: el("ui-stack", { gap: 0, menu: FAILURE_MENU, menuContext: failureFacts(scan, message) }, [node]) };
  return { kind: "callout", node };
}

/** A list of note lines, small, each with its files in a code block when it groups several. */
function noteList(w: SecurityWords, lines: NoteLine[]): ElementNode {
  const items: Child[] = [];
  for (const line of lines) {
    const text = line.files.length > 0 ? w.plural("noteFiles", line.files.length, { message: line.text }) : line.text;
    items.push(el("ui-text", { size: "small" }, [text]));
    if (line.files.length > 0) items.push(el("ui-code", {}, [line.files.join("\n")]));
  }
  return el("ui-stack", { gap: 1 }, items);
}

/** A scanner's notes, folded: closed under All scanners, open when the scanner is selected, then as the person left them. */
function scanNotes(ui: Ui, scan: ScanState, notes: string[]): ElementNode {
  const { w } = ui;
  const lines = groupNotes(notes);
  const key = `${ui.scope}:${scan.id}`;
  const all = ui.scope === ALL;
  const open = ui.notesOpen.get(key) ?? !all;
  return el("ui-disclosure", { label: all ? scan.label : w.t("notesTitle"), detail: w.plural("notes", lines.length), open }, [noteList(w, lines)], {
    toggle: (e) => ui.setNotesOpen(key, e.open),
  });
}

/** The notes no scanner took: the first few, with a button for the rest. */
function restNotes(ui: Ui, lines: NoteLine[]): Child[] {
  if (lines.length === 0) return [];
  const { w } = ui;
  const visible = ui.allNotes ? lines : lines.slice(0, NOTES_VISIBLE);
  const block: Child[] = visible.map((l) => el("ui-text", { size: "small", emphasis: "low" }, [l.files.length > 0 ? w.plural("noteFiles", l.files.length, { message: l.text }) : l.text]));
  if (lines.length > NOTES_VISIBLE) {
    const label = ui.allNotes ? w.t("showFewer") : w.t("showMore", { count: lines.length - NOTES_VISIBLE });
    block.push(el("ui-button", { size: "small", emphasis: "low" }, [label], { press: () => ui.toggleNotes() }));
  }
  return [el("ui-stack", { gap: 1 }, block)];
}

/**
 * The top of the right side for the selected row: its head, what runs, the scanners' errors and
 * warnings, then the notes. The tab's own failures (a read, an action) are toasts (failures.ts).
 */
export function scopeStatus(ui: Ui, answer: Answer | null): ElementNode {
  const { w, scope } = ui;
  const items: Child[] = [...head(ui, answer)];
  if (answer) {
    const scans = answer.scans.filter((s) => scope === ALL || s.id === scope);
    const withChecks = scope === ALL || scope === BUILTIN;
    if (scope === ALL) items.push(...scans.filter(isActive).map((s) => activity(ui, s)));
    if (withChecks) items.push(...checksLines(w, answer.checks));
    if (scope === ALL) items.push(...notReadLine(ui, answer));
    if (answer.image && scope !== BUILTIN) items.push(...imageLines(w, answer.image));
    // The callouts first, then the lines that need only a new run, together.
    const problems = [...(withChecks ? checksProblems(ui, answer.checks) : []), ...scans.map((s) => scanProblem(ui, s)).filter((p) => p !== null)];
    items.push(...problems.filter((p) => p.kind === "callout").map((p) => p.node));
    const lines = problems.filter((p) => p.kind === "line").map((p) => p.node);
    if (lines.length > 0) items.push(el("ui-stack", { gap: 1 }, lines));
    const { byScan, rest } = splitNotes(answer.notes, answer.scans);
    if (withChecks) items.push(...restNotes(ui, groupNotes(rest)));
    for (const scan of scans) {
      const notes = byScan.get(scan.id);
      if (notes && notes.length > 0) items.push(scanNotes(ui, scan, notes));
    }
  }
  return el("ui-stack", { gap: 2 }, items);
}

// The parts of the Security tab (wiki: Security plugin › The tab; mockup papote/dev#dev-security):
// the head row, a scanner's row, the checks' line, a finding's row, the section bar and the two
// dialogs. Each is built from the state the tab hands it (`Ui`) in the locale's words; none keeps
// state of its own.

import { LiveProp, el, type Child, type Drawn, type ElementNode, type StatusState, type Tone, type ToolbarItem } from "@papote/plugin/view";
import { REACH, SECTIONS, folderOf, groupNotes, isRepoPath, placeOf, sectionOf, summaryOf, type ChecksState, type Finding, type ImageState, type NoteLine, type ScanState, type Section } from "./model.ts";
import { timeOf, type SecurityWords } from "./strings.ts";

export const SETTINGS = "papote:settings/plugins/security";

/** What the parts read of the tab, and what they ask of it. */
export interface Ui {
  w: SecurityWords;
  loading: boolean;
  openScans: ReadonlySet<string>;
  section: Section;
  showSafe: boolean;
  allNotes: boolean;
  run(id: string): void;
  stop(ids?: string[]): void;
  runAll(): void;
  scanAgain(): void;
  toggleScan(id: string): void;
  setSection(section: Section): void;
  setShowSafe(show: boolean): void;
  toggleNotes(): void;
  startMark(finding: Finding): void;
  takeBack(finding: Finding): void;
  askConsent(): void;
}

/** A scanner's state as a badge on the shared vocabulary, in the locale's words. */
function stateBadge(ui: Ui, scan: ScanState): ElementNode {
  const { w } = ui;
  const [label, state]: [string, StatusState] = (() => {
    switch (scan.state) {
      case "running":
        return [w.t("stateRunning"), "running"];
      case "queued":
        return [w.t("stateQueued"), "running"];
      case "done":
        return scan.fresh ? [w.t("stateDone", { count: scan.findings ?? 0 }), "succeeded"] : [w.t("stateOutOfDate"), "warning"];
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

const isActive = (scan: ScanState): boolean => scan.state === "running" || scan.state === "queued";

/** The label of a scanner's run button. */
function runLabel(scan: ScanState, w: SecurityWords): string {
  if (scan.state === "notRun") return w.t("run");
  return scan.state === "unavailable" ? w.t("tryAgain") : w.t("runAgain");
}

/** The label of the details button while the details are open. */
function hideLabel(w: SecurityWords, scan: ScanState): string {
  return hasLongMessage(scan) ? w.t("hideDetails") : w.t("hideNotes");
}

/** The label of the details button while the details are closed. */
function showLabel(w: SecurityWords, scan: ScanState, notes: number): string {
  return hasLongMessage(scan) ? w.t("showDetails") : w.plural("notes", notes);
}

/** Whether a scanner's message says more than its one-line summary. */
function hasLongMessage(scan: ScanState): boolean {
  return scan.message !== undefined && scan.message.trim() !== summaryOf(scan.message);
}

/** The buttons and links beside a scanner's name. */
function scannerActions(ui: Ui, scan: ScanState): Child[] {
  const { w } = ui;
  const actions: Child[] = [];
  if (isActive(scan)) {
    actions.push(el("ui-button", { size: "small", emphasis: "low", tone: "danger", disabled: ui.loading }, [w.t("stop")], { press: () => ui.stop([scan.id]) }));
  }
  if (scan.on && !isActive(scan)) {
    const quiet = (scan.state === "done" && scan.fresh) || scan.state === "unavailable";
    const label = runLabel(scan, w);
    actions.push(el("ui-button", { size: "small", emphasis: quiet ? "low" : "high", disabled: ui.loading }, [label], { press: () => ui.run(scan.id) }));
  }
  if (scan.on) return actions;
  actions.push(
    scan.id === "trufflehog"
      ? el("ui-button", { size: "small", emphasis: "low" }, [w.t("turnOn")], { press: () => ui.askConsent() })
      : el("ui-link", { href: SETTINGS }, [w.t("turnOn")]),
  );
  return actions;
}

/** What a scanner row says under its name, if anything. */
function scannerDetail(ui: Ui, scan: ScanState): string | undefined {
  if (scan.state === "running" && scan.step) return ui.w.t("scannerNow", { says: scan.says ?? "", step: scan.step });
  return scan.message ?? (scan.on ? scan.says : undefined);
}

/** A list of note lines, small, each with its files in a code block when it groups several. */
function noteList(ui: Ui, lines: NoteLine[]): ElementNode {
  const items: Child[] = [];
  for (const line of lines) {
    const text = line.files.length > 0 ? ui.w.plural("noteFiles", line.files.length, { message: line.text }) : line.text;
    items.push(el("ui-text", { size: "small" }, [text]));
    if (line.files.length > 0) items.push(el("ui-code", {}, [line.files.join("\n")]));
  }
  return el("ui-stack", { gap: 1 }, items);
}

/** The button that opens a scanner's details (its whole message, its notes), and what it shows when open. */
function detailsSection(ui: Ui, scan: ScanState, noteLines: NoteLine[]): Child[] {
  const { w } = ui;
  const open = ui.openScans.has(scan.id);
  const withMessage = hasLongMessage(scan);
  const label = open ? hideLabel(w, scan) : showLabel(w, scan, noteLines.length);
  const out: Child[] = [el("ui-button", { size: "small", emphasis: "low" }, [label], { press: () => ui.toggleScan(scan.id) })];
  if (!open) return out;
  if (withMessage && scan.message) out.push(el("ui-code", {}, [scan.message]));
  if (noteLines.length > 0) out.push(noteList(ui, noteLines));
  return out;
}

export function scannerRow(ui: Ui, scan: ScanState, notes: string[]): ElementNode {
  const lines: Child[] = [el("ui-row", { gap: 2, align: "center", wrap: true }, [el("ui-text", { emphasis: scan.on ? "high" : "low" }, [scan.label]), stateBadge(ui, scan), ...scannerActions(ui, scan)])];
  const detail = scannerDetail(ui, scan);
  const noteLines = groupNotes(notes);
  let hasMore = noteLines.length > 0;
  if (detail) {
    const summary = scan.message === undefined ? detail : summaryOf(detail);
    lines.push(el("ui-text", { size: "small", tone: scan.state === "failed" ? "danger" : "neutral" }, [summary]));
    hasMore ||= scan.message !== undefined && scan.message.trim() !== summary;
  }
  if (scan.via === "docker") lines.push(el("ui-text", { size: "small" }, [ui.w.t("ranInDocker")]));
  if (hasMore) lines.push(...detailsSection(ui, scan, noteLines));
  return el("ui-stack", { gap: 1 }, lines);
}

/** The built-in checks' line, and the history's progress while it is read. */
export function checksLine(ui: Ui, checks: ChecksState): Child[] {
  const { w } = ui;
  const out: Child[] = [];
  switch (checks.state) {
    case "running":
      out.push(el("ui-row", { gap: 2, align: "center" }, [el("ui-spinner", { label: w.t("checksRunning") }), el("ui-text", { size: "small" }, [w.t("checksRunning")])]));
      break;
    case "failed":
      out.push(el("ui-text", { size: "small", tone: "danger" }, [w.t("checksFailed", { message: checks.message ?? "" })]));
      break;
    case "interrupted":
      out.push(el("ui-text", { size: "small", tone: "warning" }, [w.t("checksInterrupted")]));
      break;
    case "notRun":
      out.push(el("ui-text", { size: "small" }, [w.t("checksNotRun")]));
      break;
    default:
      if (checks.finishedAt !== undefined) out.push(el("ui-text", { size: "small" }, [w.t("checksDone", { time: timeOf(checks.finishedAt, w.locale) })]));
  }
  if (checks.history) out.push(el("ui-text", { size: "small" }, [w.t("historyProgress", { read: checks.history.read, total: checks.history.total })]));
  return out;
}

/** The line about the scanners image: its build under way, or why the last one failed. */
export function imageLine(ui: Ui, image: ImageState): ElementNode {
  const { w } = ui;
  if (image.state === "building") {
    return el("ui-row", { gap: 2, align: "center" }, [
      el("ui-spinner", { label: w.t("imageBuilding") }),
      el("ui-text", { size: "small", tone: "primary" }, [w.t("imageBuildingStep", { step: image.step ?? "" }).trim()]),
    ]);
  }
  return el("ui-text", { size: "small", tone: "danger" }, [w.t("imageFailed", { message: image.message ?? w.t("imageFailedUnknown") })]);
}

/** The tab's header: Security, the scan actions, and the way to the settings while no scanner is on. */
export function headRow(ui: Ui, scans: ScanState[]): ElementNode {
  const { w } = ui;
  const startable = scans.filter((s) => s.on && !isActive(s) && s.state !== "unavailable").length;
  const running = scans.filter(isActive).length;
  const items: ToolbarItem[] = [
    { key: "again", label: ui.loading ? w.t("reading") : w.t("scanAgain"), disabled: ui.loading, show: "auto" },
    { key: "runAll", label: startable === 0 ? w.t("runAll") : w.t("runAllCount", { count: startable }), tone: "primary", disabled: ui.loading || startable === 0 },
    ...(running > 0 ? [{ key: "stopAll", label: w.t("stopAllCount", { count: running }), tone: "danger" as const, disabled: ui.loading }] : []),
  ];
  const actions: Record<string, () => void> = { again: () => ui.scanAgain(), runAll: () => ui.runAll(), stopAll: () => ui.stop() };
  const children: ElementNode[] = [];
  if (startable === 0 && running === 0) children.push(el("ui-page-meta", {}, [el("ui-link", { href: SETTINGS }, [w.t("turnScannersOn")])]));
  children.push(el("ui-page-toolbar", { label: w.t("scansBar"), overflowLabel: w.t("moreScanActions"), items }, [], { press: ({ key }) => actions[key]?.() }));
  return el("ui-page-header", { title: w.t("title"), icon: "shield" }, children);
}

/** The notes left over after the scanners took theirs: the first few, with a button for the rest. */
export function notesBlock(ui: Ui, lines: NoteLine[], visibleCount: number): Child[] {
  if (lines.length === 0) return [];
  const { w } = ui;
  const visible = ui.allNotes ? lines : lines.slice(0, visibleCount);
  const block: Child[] = visible.map((l) => el("ui-text", { size: "small", emphasis: "low" }, [l.files.length > 0 ? w.plural("noteFiles", l.files.length, { message: l.text }) : l.text]));
  if (lines.length > visibleCount) {
    const label = ui.allNotes ? w.t("showFewer") : w.t("showMore", { count: lines.length - visibleCount });
    block.push(el("ui-button", { size: "small", emphasis: "low" }, [label], { press: () => ui.toggleNotes() }));
  }
  return [el("ui-stack", { gap: 1 }, block)];
}

/**
 * The findings pane's own toolbar: the section chips, with the count of findings not marked safe
 * in each, and the "marked safe" checkbox. A box around it names the wand's place, which a
 * `ui-page-toolbar` takes no `menu` for.
 */
export function sectionBar(ui: Ui, findings: Finding[]): ElementNode {
  const { w } = ui;
  const counts = new Map<Section, number>();
  for (const f of findings) if (!f.accepted) counts.set(sectionOf(f.kind), (counts.get(sectionOf(f.kind)) ?? 0) + 1);
  const chips = SECTIONS.map((s) =>
    el("ui-chip", { selected: ui.section === s.key, label: w.t("sectionChip", { section: w.t(s.label), count: counts.get(s.key) ?? 0 }) }, [], { press: () => ui.setSection(s.key) }),
  );
  const safeCount = findings.filter((f) => f.accepted).length;
  // Names the place `security.findings`: the shell adds its wand, whose one preset, "Investigate all
  // findings", opens a new conversation with security.investigator, the prompt unsent.
  const open = findings.filter((f) => !f.accepted).length;
  const safe = el("ui-checkbox", { label: w.t("showSafe", { count: safeCount }), checked: ui.showSafe }, [], { change: (e) => ui.setShowSafe(e.checked) });
  return el("ui-stack", { gap: 0, menu: "security.findings", menuContext: { open: String(open) } }, [
    el("ui-page-toolbar", { label: w.t("findingsBar") }, [...chips, safe]),
  ]);
}

/** Where a finding is: its place, and the commit that added it when there is one. */
function whereOf(ui: Ui, finding: Finding): string {
  if (!finding.commit) return placeOf(finding);
  const added = finding.kind === "history" || finding.kind === "secret" ? ui.w.t("addedIn", { commit: finding.commit }) : finding.commit;
  return `${placeOf(finding)} · ${added}`;
}

function findingFacts(ui: Ui, finding: Finding): string[] {
  const { w } = ui;
  const facts: string[] = [w.t("foundBy", { sources: finding.foundBy.join(", ") })];
  if (finding.severity && finding.severity !== "unknown") facts.unshift(finding.severity);
  if (finding.pushed === true) facts.push(w.t("pushed"));
  if (finding.verified === true) facts.push(w.t("verified"));
  return facts;
}

/** The tone of a finding's kind badge. */
function kindTone(finding: Finding): Tone {
  if (finding.accepted) return "neutral";
  return sectionOf(finding.kind) === "secrets" ? "danger" : "warning";
}

/** The links and buttons under a finding. */
function findingActions(ui: Ui, finding: Finding): Child[] {
  const { w } = ui;
  const actions: Child[] = [];
  if (isRepoPath(finding.path) && finding.kind !== "imageVulnerability") actions.push(el("ui-link", { href: `file:${finding.path}` }, [w.t("openInFiles")]));
  if (finding.link) actions.push(el("ui-link", { href: finding.link }, [w.t("readMore")]));
  if (!finding.accepted) actions.push(el("ui-button", { size: "small", emphasis: "low" }, [w.t("markSafe")], { press: () => ui.startMark(finding) }));
  else if (finding.accepted.rule !== "line") actions.push(el("ui-button", { size: "small", emphasis: "low" }, [w.t("takeBack")], { press: () => ui.takeBack(finding) }));
  return actions;
}

export function findingRow(ui: Ui, finding: Finding): ElementNode {
  const { w } = ui;
  const lines: Child[] = [
    el("ui-row", { gap: 2, align: "center", wrap: true }, [el("ui-badge", { tone: kindTone(finding) }, [finding.kind]), el("ui-text", { emphasis: finding.accepted ? "low" : "high" }, [finding.what])]),
    el("ui-text", { size: "small" }, [[whereOf(ui, finding), ...findingFacts(ui, finding)].join(" · ")]),
  ];
  const reach = Object.hasOwn(REACH, finding.kind) ? REACH[finding.kind] : undefined;
  if (reach && !finding.accepted) lines.push(el("ui-text", { size: "small" }, [w.t(reach)]));
  if (finding.fix) lines.push(el("ui-text", { size: "small" }, [w.t("fix", { fix: finding.fix })]));
  if (finding.accepted) {
    const who = [finding.accepted.by, finding.accepted.at].filter(Boolean).join(" · ");
    const text = [w.t("markedSafe", { reason: finding.accepted.reason }), ...(who ? [who] : [])].join(" · ");
    lines.push(el("ui-text", { size: "small", tone: "success" }, [text]));
  }
  lines.push(el("ui-row", { gap: 3, align: "center", wrap: true }, findingActions(ui, finding)));
  return el("ui-stack", { gap: 1, padBlock: 2 }, lines);
}

/** The Mark safe dialog's state: what is marked, and whether a reason is given. */
export interface MarkState {
  wholeFolder: boolean;
  hasReason: boolean;
}

/** What the Mark safe dialog asks of the tab. */
export interface MarkActions {
  setWholeFolder(whole: boolean): void;
  setReason(reason: string): void;
  confirm(): void;
  close(): void;
}

/**
 * The Mark safe dialog, built once per finding and then updated in place (the confirm button's
 * `disabled`, the choice), so its text area keeps the caret while the person types.
 */
export function markDialog(w: SecurityWords, finding: Finding, act: MarkActions): Drawn<MarkState> {
  const folder = folderOf(finding.path);
  const choice = el("ui-radio-group", { label: w.t("whatIsSafe"), value: "finding", options: [{ value: "finding", label: w.t("thisFinding") }, { value: "folder", label: w.t("wholeFolder", { folder }) }] }, [], {
    change: (e) => act.setWholeFolder(e.value === "folder"),
  });
  const confirm = el("ui-button", { tone: "primary", disabled: true }, [w.t("confirmMark")], { press: () => act.confirm() });
  const node = el(
    "ui-dialog",
    { open: true, title: w.t("markTitle") },
    [
      el("ui-text", {}, [`${finding.what} · ${placeOf(finding)}`]),
      choice,
      el("ui-text-area", { label: w.t("why"), placeholder: w.t("whyPlaceholder"), value: "", rows: 3 }, [], { input: (e) => act.setReason(e.value) }),
      el("ui-text", { size: "small" }, [w.t("keptWhere")]),
      el("ui-button", { emphasis: "low" }, [w.t("cancel")], { press: () => act.close() }),
      confirm,
    ],
    { close: () => act.close() },
  );
  const disabled = new LiveProp(confirm, "disabled");
  const value = new LiveProp(choice, "value");
  return { node, update: (state) => [...disabled.set(!state.hasReason), ...value.set(state.wholeFolder ? "folder" : "finding")] };
}

export function consentDialog(w: SecurityWords, close: () => void): ElementNode {
  return el(
    "ui-dialog",
    { open: true, title: w.t("consentTitle"), size: "small" },
    [
      el("ui-text", {}, [w.t("consentText")]),
      el("ui-text", { size: "small" }, [w.t("consentWhere")]),
      el("ui-button", { emphasis: "low" }, [w.t("keepOff")], { press: close }),
      el("ui-link", { href: SETTINGS }, [w.t("accept")]),
    ],
    { close },
  );
}

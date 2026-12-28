// The parts of the Security tab (wiki: Security plugin › The tab; mockup papote/dev#dev-security):
// the head row, a finding's row, the section bar and the two dialogs; the list of scanners is in
// scanners.ts, the top of the right side in status.ts. Each is built from the state the tab hands
// it (`Ui`) in the locale's words; none keeps state of its own.

import { LiveProp, el, type Child, type Drawn, type ElementNode, type Tone, type ToolbarItem } from "@papote/plugin/view";
import { REACH, SECTIONS, folderOf, isActive, isRepoPath, placeOf, sectionOf, type Finding, type ScanState, type Section } from "./model.ts";
import type { SecurityWords } from "./strings.ts";

export const SETTINGS = "papote:settings/plugins/security";

/** What the parts read of the tab, and what they ask of it. */
export interface Ui {
  w: SecurityWords;
  loading: boolean;
  /** The selected row of the list: ALL, BUILTIN or a scanner's id. */
  scope: string;
  section: Section;
  showSafe: boolean;
  allNotes: boolean;
  /** Whether a scanner's notes are unfolded, by `<scope>:<scanner>`, once the person folded or unfolded them. */
  notesOpen: ReadonlyMap<string, boolean>;
  select(scope: string): void;
  run(id: string): void;
  stop(ids?: string[]): void;
  runAll(): void;
  scanAgain(): void;
  setNotesOpen(key: string, open: boolean): void;
  setSection(section: Section): void;
  setShowSafe(show: boolean): void;
  toggleNotes(): void;
  startMark(finding: Finding): void;
  takeBack(finding: Finding): void;
  askConsent(): void;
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

/**
 * The findings pane's own toolbar: the section chips, with the count of findings not marked safe
 * in each, and the "marked safe" checkbox. A box around it names the wand's place, which a
 * `ui-page-toolbar` takes no `menu` for; the toolbar's last control, the row of the checkbox, is
 * the wand's slot, so the wand stands after the checkbox, never on a row of its own under the
 * toolbar: where the controls have no room on one row, the checkbox and the wand wrap together.
 */
export function sectionBar(ui: Ui, findings: Finding[]): ElementNode {
  const { w } = ui;
  const counts = new Map<Section, number>();
  for (const f of findings) if (!f.accepted) counts.set(sectionOf(f.kind), (counts.get(sectionOf(f.kind)) ?? 0) + 1);
  const chips = SECTIONS.map((s) =>
    el("ui-chip", { selected: ui.section === s.key, label: w.t("sectionChip", { section: w.t(s.label), count: counts.get(s.key) ?? 0 }) }, [], { press: () => ui.setSection(s.key) }),
  );
  const safeCount = findings.filter((f) => f.accepted).length;
  // Names the place `security.findings`: the shell adds its wand (in the `wandSlot` row), whose one
  // preset, "Investigate all findings", opens a new conversation with security.investigator, the prompt unsent.
  const open = findings.filter((f) => !f.accepted).length;
  const safe = el("ui-checkbox", { label: w.t("showSafe", { count: safeCount }), checked: ui.showSafe }, [], { change: (e) => ui.setShowSafe(e.checked) });
  return el("ui-stack", { gap: 0, menu: "security.findings", menuContext: { open: String(open) } }, [
    el("ui-page-toolbar", { label: w.t("findingsBar") }, [...chips, el("ui-row", { gap: 2, align: "center", wandSlot: true }, [safe])]),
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

/** Whether a scanner's link is an https URL, the only kind drawn as a link. */
export function isHttpsLink(link: string): boolean {
  try {
    return new URL(link).protocol === "https:";
  } catch {
    return false;
  }
}

/** The links and buttons under a finding. */
export function findingActions(ui: Ui, finding: Finding): Child[] {
  const { w } = ui;
  const actions: Child[] = [];
  if (isRepoPath(finding.path) && finding.kind !== "imageVulnerability") actions.push(el("ui-link", { href: `file:${finding.path}` }, [w.t("openInFiles")]));
  if (finding.link) {
    actions.push(isHttpsLink(finding.link) ? el("ui-link", { href: finding.link }, [w.t("readMore")]) : el("ui-text", { size: "small" }, [finding.link]));
  }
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

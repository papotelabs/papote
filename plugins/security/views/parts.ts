// The parts of the Security tab (wiki: Security plugin › The tab; mockup papote/dev#dev-security):
// the head row, a finding's row, the section bar and the two dialogs; the list of scanners is in
// scanners.ts, the top of the right side in status.ts. Each is built from the state the tab hands
// it (`Ui`) in the locale's words; none keeps state of its own.

import { LiveProp, el, type Child, type Drawn, type ElementNode, type Tone, type ToolbarItem } from "@papote/plugin/view";
import { ALL, REACH, SECTIONS, claimsZero, folderOf, hasFile, isActive, kindKey, placeOf, sectionOf, shownCount, type Answer, type Finding, type ScanState, type Section } from "./model.ts";
import type { SecurityWords } from "./strings.ts";

export const SETTINGS = "papote:settings/plugins/security";

/** The plugin's settings at the setting `key` (a scanner's id is its on/off setting's key): the shell brings it into view and rings it. */
export const settingOf = (key: string): string => `${SETTINGS}#setting-${key}`;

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
  notesOpen: { get(key: string): boolean | undefined };
  /** What found a finding, in words: the leak checks, a scanner's name. */
  nameOf(source: string): string;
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
export function sectionBar(ui: Ui, findings: Finding[], answer: Answer): ElementNode {
  const { w } = ui;
  const counts = new Map<Section, number>();
  for (const f of findings) if (!f.accepted) counts.set(sectionOf(f.kind), (counts.get(sectionOf(f.kind)) ?? 0) + 1);
  // "Secrets 0" only once a zero may be claimed for the row (and, under All scanners, the section); else "Secrets".
  const chips = SECTIONS.map((s) => {
    const count = shownCount(counts.get(s.key) ?? 0, claimsZero(answer, ui.scope, ui.scope === ALL ? s.key : undefined));
    const label = count === undefined ? w.t(s.label) : w.t("sectionChip", { section: w.t(s.label), count });
    return el("ui-chip", { selected: ui.section === s.key, label }, [], { press: () => ui.setSection(s.key) });
  });
  const safeCount = findings.filter((f) => f.accepted).length;
  // Names the place `security.findings`: the shell adds its wand (in the `wandSlot` row), whose one
  // preset, "Investigate all findings", opens a new conversation with security.investigator, the
  // prompt unsent. The prompt counts the workspace's open findings: never "0 open now" unchecked.
  const open = shownCount(answer.findings.filter((f) => !f.accepted).length, claimsZero(answer, ALL));
  const safe = el("ui-checkbox", { label: w.t("showSafe", { count: safeCount }), checked: ui.showSafe }, [], { change: (e) => ui.setShowSafe(e.checked) });
  const openNow = open === undefined ? w.t("openNotChecked") : w.t("openNow", { count: open });
  return el("ui-stack", { gap: 0, menu: "security.findings", menuContext: { open: openNow } }, [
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
  const facts: string[] = [w.t("foundBy", { sources: finding.foundBy.map((source) => ui.nameOf(source)).join(", ") })];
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

/** A quiet link at the size of the small text around it: repeated under each finding, it must not outweigh it. */
const quietLink = (href: string, label: string): ElementNode => el("ui-text", { size: "small" }, [el("ui-link", { href, emphasis: "low" }, [label])]);

/** The links and buttons under a finding; each button's accessible name says which finding it acts on. */
export function findingActions(ui: Ui, finding: Finding): Child[] {
  const { w } = ui;
  const actions: Child[] = [];
  const named = { what: finding.what, place: placeOf(finding) };
  if (hasFile(finding)) actions.push(quietLink(`file:${finding.path}`, w.t("openInFiles")));
  if (finding.link) actions.push(isHttpsLink(finding.link) ? quietLink(finding.link, w.t("readMore")) : el("ui-text", { size: "small" }, [finding.link]));
  if (!finding.accepted) actions.push(el("ui-button", { size: "small", emphasis: "low", label: w.t("markSafeOf", named) }, [w.t("markSafe")], { press: () => ui.startMark(finding) }));
  else if (finding.accepted.rule !== "line") actions.push(el("ui-button", { size: "small", emphasis: "low", label: w.t("takeBackOf", named) }, [w.t("takeBack")], { press: () => ui.takeBack(finding) }));
  return actions;
}

export function findingRow(ui: Ui, finding: Finding): ElementNode {
  const { w } = ui;
  const kind = kindKey(finding.kind);
  const lines: Child[] = [
    el("ui-row", { gap: 2, align: "center", wrap: true }, [el("ui-badge", { tone: kindTone(finding) }, [kind ? w.t(kind) : finding.kind]), el("ui-text", { emphasis: finding.accepted ? "low" : "high" }, [finding.what])]),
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

/** The Mark safe dialog's state: what is marked, whether a reason is given, the write under way, why it was refused. */
export interface MarkState {
  wholeFolder: boolean;
  hasReason: boolean;
  busy: boolean;
  error: string | null;
}

/** What the Mark safe dialog asks of the tab. */
export interface MarkActions {
  setWholeFolder(whole: boolean): void;
  setReason(reason: string): void;
  confirm(): void;
  close(): void;
}

/**
 * The Mark safe form, built once per finding and then updated in place (whether it can be sent,
 * the write under way, its refusal, the choice), so its text area is never drawn again: the caret
 * and what is typed stay. A refusal is the dialog's `error`, the form kept open. `reason`: what the
 * person had typed when the dialog was left (the tab keeps it); nothing is marked until Confirm.
 */
export function markDialog(w: SecurityWords, finding: Finding, act: MarkActions, reason = ""): Drawn<MarkState> {
  const folder = folderOf(finding.path);
  const choice = el("ui-radio-group", { label: w.t("whatIsSafe"), value: "finding", options: [{ value: "finding", label: w.t("thisFinding") }, { value: "folder", label: w.t("wholeFolder", { folder }) }] }, [], {
    change: (e) => act.setWholeFolder(e.value === "folder"),
  });
  const node = el(
    "ui-form-dialog",
    { open: true, title: w.t("markTitle"), submitLabel: w.t("confirmMark"), cancelLabel: w.t("cancel"), submitDisabled: true },
    [
      el("ui-text", { emphasis: "high" }, [`${finding.what} · ${placeOf(finding)}`]),
      choice,
      el("ui-text-area", { label: w.t("why"), placeholder: w.t("whyPlaceholder"), hint: w.t("keptWhere"), value: reason, rows: 3, keep: "mark.reason" }, [], { input: (e) => act.setReason(e.value), submit: () => act.confirm() }),
    ],
    { submit: () => act.confirm(), close: () => act.close() },
  );
  const live = { disabled: new LiveProp(node, "submitDisabled"), busy: new LiveProp(node, "busy"), error: new LiveProp(node, "error"), value: new LiveProp(choice, "value") };
  return {
    node,
    update: (state) => [...live.disabled.set(!state.hasReason), ...live.busy.set(state.busy ? true : null), ...live.error.set(state.error), ...live.value.set(state.wholeFolder ? "folder" : "finding")],
  };
}

/**
 * Asks before TruffleHog is turned on: a yes/no question with nothing to fill in, so the library's
 * `ui-confirm`, whose buttons it draws (Keep it off, then Open the settings). The main action only
 * goes to TruffleHog's setting, where the person turns it on: `open` never turns the scanner on.
 */
export function consentDialog(w: SecurityWords, act: { open(): void; close(): void }): ElementNode {
  return el(
    "ui-confirm",
    { open: true, title: w.t("consentTitle"), text: w.t("consentText"), confirmLabel: w.t("openSettings"), cancelLabel: w.t("keepOff"), tone: "primary" },
    [el("ui-text", { emphasis: "high", tone: "warning" }, [w.t("consentLeaves")]), el("ui-text", { size: "small" }, [w.t("consentWhere")])],
    { confirm: () => act.open(), close: () => act.close() },
  );
}

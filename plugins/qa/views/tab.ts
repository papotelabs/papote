// The QA tab: a page header (the branch and last run, Run QA and Fix all), what Run QA cannot do
// and why, the panel of a run under way (with Stop), the findings (filters, table, the selected
// one's detail), the past runs, or an empty state before the first run. Ignoring a finding asks why
// in a dialog; Fix and Fix all start conversations (views/fixRun.ts); Run QA approves and runs the
// QA agent as an automation (views/runQa.ts). The backend sends `changed` after each change and
// `automation` when the core's state of Run QA changes: the tab reads again, or takes the state.
// What fails (a read, an ignore, a restore) is told in a toast, never drawn here (failures.ts).
// Bundled into dist/views/tab.js by `pnpm build`.

import {
  ROOT_ID, ReadTeller, call, el, fail, insert, onEnvironmentChange, onInit, onViewEvent, onVisibilityChange, reason, remove, send, setProp, setText, tellWrite, text, toast, visible,
  type MutationRecord, type WireElement,
} from "@papote/plugin/view";
import { CHANGED, type Finding, type FindingKind, type FindingState, type Overview, type RunRow, type Severity } from "../shared/types.ts";
import { UNKNOWN, applyEvent, readAutomation, runQaLook, settingsHref, type Known, type RunQaLook } from "./automation.ts";
import { detailView } from "./detail.ts";
import { TOAST, again, notLoadedPage } from "./failures.ts";
import { filterBar, findingsTable, type FindingsActions } from "./findings.ts";
import { fixFindings } from "./fixRun.ts";
import { ignoreDialog } from "./ignoreDialog.ts";
import { NO_FILTERS, applyFilters, readFindings, readOverview, readRuns, toggled, type Filters } from "./model.ts";
import { lastRunLine, runsTable } from "./runs.ts";
import { clock, runPanel, type RunPanel } from "./runPanel.ts";
import { pressRunQa, stopRun } from "./runQa.ts";
import { strings, type Key, type Strings } from "./strings.ts";

const CONVERSATION = /^c_[A-Za-z0-9_-]{1,64}$/;

let s: Strings = strings("en");
let overview: Overview | null = null;
let runs: RunRow[] = [];
let findings: Finding[] = [];
let automation: Known = UNKNOWN;
let filters: Filters = NO_FILTERS;
let selected: string | null = null;
let loaded = false;
/** Nothing was ever read and the last read failed: the page says it is not loaded. */
let unread = false;
let page: ReturnType<typeof build> | null = null;
/** The panel of the run drawn now, and the timer that keeps its elapsed time. */
let panel: RunPanel | null = null;
let timer: ReturnType<typeof setInterval> | null = null;
const loadRead = new ReadTeller(TOAST.load);

const actions: FindingsActions = {
  toggleKind: (kind: FindingKind) => change({ kinds: toggled(filters.kinds, kind) }),
  toggleSeverity: (severity: Severity) => change({ severities: toggled(filters.severities, severity) }),
  setState: (state: FindingState | "all") => change({ state }),
  setShowIgnored: (showIgnored: boolean) => change({ showIgnored }),
  select: (id: string) => {
    selected = id;
    drawContent();
  },
  fix: (finding) => void fixFindings(s, [finding]),
  ignore: (finding) => page?.dialog.open(finding),
  restore: (finding) => void restore(finding),
};

function change(next: Partial<Filters>): void {
  filters = { ...filters, ...next };
  drawContent();
}

/** The new findings the filters show: what Fix all sends. */
const fixable = (): Finding[] => applyFilters(findings, filters).filter((f) => f.state === "new");
const look = (): RunQaLook => runQaLook(s, automation, overview?.running ?? null);

function build() {
  const dialog = ignoreDialog(s, ignore);
  const runQaText = text(s.t("runQa"));
  const fixAllText = text(s.t("fixAll", { count: fixable().length }));
  const runQa = el("ui-button", { icon: "play", disabled: true }, [runQaText], { press: () => void pressRunQa({ s, put: putAutomation, reread: readAutomationNow }, automation, look()) });
  const fixAll = el("ui-button", { icon: "wrench", disabled: true }, [fixAllText], { press: () => void fixFindings(s, fixable()) });
  const header = el("ui-page-header", { title: s.t("title"), icon: "bug" }, [
    el("ui-page-toolbar", { label: s.t("actions"), overflowLabel: s.t("moreActions") }, [runQa, fixAll]),
  ]);
  const content = el("ui-stack", { gap: 3, pad: 3 }, []);
  const root = el("ui-stack", { gap: 0 }, [header, content, dialog.node]);
  return { root, header, content, dialog, runQa, runQaText, fixAll, fixAllText, drawn: 0 };
}

function drawPage(): MutationRecord[] {
  const out: MutationRecord[] = page ? [remove(ROOT_ID, 0)] : [];
  page = build();
  out.push(insert(ROOT_ID, 0, page.root));
  return out;
}

function findingsParts(): WireElement[] {
  const shown = applyFilters(findings, filters);
  const chosen = findings.find((f) => f.id === selected);
  return [
    el("ui-heading", { level: 3 }, [s.t("findings")]),
    filterBar(s, filters, overview?.counts.ignored ?? 0, actions),
    findingsTable(s, shown, selected, actions),
    ...(chosen ? [detailView(s, chosen, { fix: actions.fix, markFixed: (f) => void markFixed(f), ignore: actions.ignore, restore: actions.restore }, runs)] : []),
  ];
}

/** Why Run QA cannot run, under the header, with the link to the plugin's settings when a grant is missing. */
function noticeParts(now: RunQaLook): WireElement[] {
  if (now.notice === null) return [];
  return [
    el("ui-row", { gap: 2, wrap: true, align: "center" }, [
      el("ui-text", { size: "small", emphasis: "low" }, [now.notice]),
      ...(now.link ? [el("ui-link", { href: settingsHref() }, [s.t("linkGrant")])] : []),
    ]),
  ];
}

/** The run panel: the QA run going, or the automation's alone while the agent has not begun a run. */
function panelNow(): RunPanel | null {
  const running = overview?.running ?? null;
  const going = automation.state?.running;
  if (!running && !going) return null;
  const conversation = [going?.conversation, running?.conversation].find((c) => c !== undefined && CONVERSATION.test(c));
  const findingCount = running ? (runs.find((r) => r.id === running.id)?.findingCount ?? running.findingIds.length) : 0;
  return runPanel(s, { run: running, findingCount, conversation, now: Date.now() }, () => void stopRun(s, running?.id));
}

/** What stands in the page's body: the not-loaded place, the empty state, or the run, findings and past runs. */
function contentParts(): WireElement[] {
  if (!loaded) return unread ? [notLoadedPage(s, "notLoaded", () => void refresh(true))] : [];
  const last = overview?.lastRun ?? null;
  if (runs.length === 0 && !panel) return [el("ui-empty", { title: s.t("emptyTitle"), text: s.t("emptyText"), icon: "bug" })];
  return [
    lastRunLine(s, last),
    ...(panel ? [panel.node] : []),
    ...findingsParts(),
    ...(runs.length > 0 ? [el("ui-heading", { level: 3 }, [s.t("runs")]), runsTable(s, runs)] : []),
  ];
}

/** Keeps the panel's elapsed time each second, while the run goes and the view shows. */
function syncTimer(): void {
  const want = panel?.elapsed != null && visible();
  if (!want && timer !== null) {
    clearInterval(timer);
    timer = null;
  } else if (want && timer === null) {
    timer = setInterval(tick, 1000);
  }
}

function tick(): void {
  if (!panel?.elapsed || panel.startedAt === null) return;
  send(setText(panel.elapsed, clock(Date.now() - panel.startedAt)));
}

/** Draws the body again, and the header's buttons. */
function drawContent(): void {
  if (!page) return;
  const { content, header } = page;
  const out: MutationRecord[] = [];
  for (let i = page.drawn - 1; i >= 0; i -= 1) out.push(remove(content, i));
  panel = loaded ? panelNow() : null;
  const now = look();
  const parts = [...noticeParts(now), ...contentParts()];
  parts.forEach((part, i) => out.push(insert(content, i, part)));
  page.drawn = parts.length;
  const fixCount = fixable().length;
  send(
    ...out,
    setProp(header, "meta", overview?.running?.branch ?? overview?.lastRun?.branch ?? null),
    setText(page.runQaText, s.t(now.label)),
    setProp(page.runQa, "disabled", now.disabled),
    setText(page.fixAllText, s.t("fixAll", { count: fixCount })),
    setProp(page.fixAll, "disabled", fixCount === 0),
  );
  syncTimer();
}

/** The backend's three answers, checked; or why they could not be read, as the toast says it. */
async function readNow(): Promise<{ overview: Overview; runs: RunRow[]; findings: Finding[] } | string> {
  try {
    const [o, r, f] = await Promise.all([call("overview", {}), call("runs", {}), call("findings", {})]);
    const read = { overview: readOverview(o), runs: readRuns(r), findings: readFindings(f) };
    if (read.overview === null || read.runs === null || read.findings === null) return s.t("loadFailed", { reason: s.t("unreadable") });
    return { overview: read.overview, runs: read.runs, findings: read.findings };
  } catch (error) {
    return s.t("loadFailed", { reason: reason(error) });
  }
}

/** Reads, then draws. `asked`: by the person (Retry), so a failure is told again. */
async function refresh(asked = false): Promise<void> {
  const answer = await readNow();
  loadRead.end(typeof answer === "string" ? answer : null, asked, again(s, () => void refresh(true)));
  if (typeof answer === "string") {
    // What was read before stays; with nothing, the page says it is not loaded.
    unread = !loaded;
    if (unread) drawContent();
    return;
  }
  unread = false;
  loaded = true;
  ({ overview, runs, findings } = answer);
  if (selected && !findings.some((f) => f.id === selected)) selected = null;
  drawContent();
}

/** Keeps what is known of Run QA, and draws. */
function putAutomation(next: Known): void {
  automation = next;
  drawContent();
}

/** Reads the backend's `automation`; a failure is told in a toast and leaves Run QA disabled. */
async function readAutomationNow(): Promise<void> {
  try {
    const known = readAutomation(await call("automation", {}));
    if (known === null) throw new Error(s.t("unreadable"));
    putAutomation(known);
  } catch (error) {
    fail(s.t("automationFailed", { reason: reason(error) }), { id: TOAST.automation });
    putAutomation({ ...UNKNOWN, read: true });
  }
}

/** Ignores `finding` for `why`; answers whether the backend took it. Not ignored, the toast says why and the dialog stays. */
async function ignore(finding: Finding, why: string): Promise<boolean> {
  return write("ignore", { id: finding.id, reason: why }, finding, "ignoring", "ignored", "ignoreFailed", TOAST.ignore);
}

async function restore(finding: Finding): Promise<void> {
  await write("restore", { id: finding.id }, finding, "restoring", "restored", "restoreFailed", TOAST.restore);
}

async function markFixed(finding: Finding): Promise<void> {
  await write("markFixed", { id: finding.id }, finding, "markingFixed", "markedFixed", "markFixedFailed", TOAST.markFixed);
}

/** Calls the backend's `method`, telling its start when slow and how it ended; answers whether it worked. */
async function write(
  method: string, args: Record<string, unknown>, finding: Finding,
  starting: Key, done: Key, failed: Key, id: string,
): Promise<boolean> {
  const telling = tellWrite(id, s.t(starting, { title: finding.title }));
  try {
    await call(method, args);
    const text = s.t(done, { title: finding.title });
    if (!telling.done(text)) toast(text, { id });
    // The backend's `changed` event redraws.
    return true;
  } catch (error) {
    telling.failed(s.t(failed, { title: finding.title, reason: reason(error) }));
    return false;
  }
}

onViewEvent(CHANGED, () => refresh());
onViewEvent("automation", (data) => putAutomation(applyEvent(automation, data)));

onVisibilityChange((shown) => {
  if (shown) tick();
  syncTimer();
});

onEnvironmentChange(({ locale }, changed) => {
  if (!changed.includes("locale")) return;
  s = strings(locale);
  send(...drawPage());
  drawContent();
});

onInit(async (_context, init) => {
  s = strings(init.locale);
  send(...drawPage());
  await Promise.all([refresh(), readAutomationNow()]);
});

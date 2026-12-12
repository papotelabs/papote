// The Security tab (wiki: Security plugin › The tab; mockup papote/dev#dev-security), run by the
// shell in a Web Worker. Left, the built-in checks and the scanners: each one's state, Run, and a
// link to the plugin's settings to turn it on (TruffleHog asks first: it sends secrets to their
// providers). Right, the findings in four sections, the notes on top; each finding names where it
// is (never a value), what found it, and offers Open in Files, Mark safe… (a reason is required)
// or Take back.
//
// The page is built once and its parts are replaced alone (`Region`), so a poll never resets the
// person's scroll in the other pane, nor the Mark safe dialog they are typing in. While anything
// runs (a scanner, the image's build, the backend's checks) the tab polls `scans`, which carries
// the states alone, and reads the findings again only when a result changed.

import { LiveProp, ROOT_ID, Region, call, el, environment, errorMessage, insert, onDispose, onEnvironmentChange, onInit, onVisibilityChange, poller, send, type Child, type MutationRecord, type ViewSize } from "@papote/plugin/view";
import { asAnswer, asStates, busy, folderOf, groupNotes, resultKey, sectionOf, splitNotes, type Answer, type Finding, type Section, type States } from "./model.ts";
import { checksLine, consentDialog, findingRow, headRow, imageLine, markDialog, notesBlock, scannerRow, sectionBar, type MarkActions, type Ui } from "./parts.ts";
import { strings, type SecurityWords } from "./strings.ts";

const POLL_MS = 10_000;
/** How many notes not a scanner's show before "Show N more". */
const NOTES_VISIBLE = 2;

let w: SecurityWords = strings("en");
let size: ViewSize = "regular";
let answer: Answer | null = null;
/** Why the last read failed; cleared by the next answer. */
let readError: string | null = null;
/** Why the person's last action (Stop, Mark safe, Take back) failed; kept until their next action. */
let actionError: string | null = null;
let section: Section = "secrets";
let showSafe = false;
let loading = false;
let marking: Finding | null = null;
let reason = "";
let wholeFolder = false;
let consent = false;
/** The scanners whose details (full message, notes) are open. */
const openScans = new Set<string>();
let allNotes = false;
/** Bumped when the findings, or the states, change: what the regions are keyed by. */
let findingsVersion = 0;
let statesVersion = 0;
let statesJson = "";

// The page: built once, each region replaced alone.
const head = new Region();
const left = new Region();
const right = new Region();
const dialog = new Region();
const leftScroll = el("ui-scroll", { label: "" }, [left.node]);
const rightScroll = el("ui-scroll", { label: "" }, [right.node]);
const splitter = el("ui-splitter", { label: "", value: 32, min: 20, max: 50, direction: "row" }, [leftScroll, rightScroll]);
const direction = new LiveProp(splitter, "direction");
const labels = { layout: new LiveProp(splitter, "label"), scanners: new LiveProp(leftScroll, "label"), findings: new LiveProp(rightScroll, "label") };
let built = false;

/** What the next read asks: a handler and its arguments, or null for the poll of `scans`. */
let request: { handler: string; args: Record<string, unknown> } | null = null;

/** What a read brought: a whole answer, or the states alone. */
type Read = { full: Answer } | { states: States };

function userAction(): void {
  actionError = null;
}

/** Reads through `handler` (`findings`, `runAll`) with `args`, draws, and polls while anything runs. */
function load(args: Record<string, unknown> = {}, handler = "findings"): Promise<void> {
  request = { handler, args };
  poll.start();
  return poll.now();
}

const poll = poller<Read>({
  read: async () => {
    const asked = request;
    request = null;
    if (!asked && answer) {
      const states = asStates(await call<unknown>("scans", {}));
      if (resultKey(states) === resultKey(answer)) return { states };
    }
    loading = asked !== null;
    if (loading) render();
    const { handler, args } = asked ?? { handler: "findings", args: {} };
    return { full: asAnswer(await call<unknown>(handler, args)) };
  },
  onAnswer: (got) => {
    loading = false;
    readError = null;
    if ("full" in got) {
      answer = got.full;
      findingsVersion += 1;
    } else if (answer) {
      // The image is absent once its build ended: it goes with the old states.
      const { image: _ended, ...kept } = answer;
      answer = { ...kept, ...got.states };
    }
    if (answer) noteStates(answer);
    render();
    if (request === null && answer && !busy(answer)) poll.stop();
  },
  onError: (e) => {
    loading = false;
    readError = errorMessage(e);
    render();
    if (request === null) poll.stop();
  },
  everyMs: POLL_MS,
  readOnStart: false,
});

/** Bumps `statesVersion` when the states drawn on the left changed. */
function noteStates(states: States): void {
  const json = JSON.stringify([states.scans, states.image ?? null, states.checks]);
  if (json !== statesJson) {
    statesJson = json;
    statesVersion += 1;
  }
}

/** Stops `scanners` (none: every one running), then reads again. */
async function stop(scanners?: string[]): Promise<void> {
  userAction();
  try {
    await call("stop", scanners ? { scanners } : {});
  } catch (e) {
    actionError = w.t("stopFailed", { reason: errorMessage(e) });
  }
  await load();
}

async function mark(finding: Finding): Promise<void> {
  userAction();
  const target = wholeFolder ? { path: folderOf(finding.path) } : { id: finding.id, path: finding.path, what: finding.what };
  try {
    await call("allow", { ...target, reason: reason.trim() });
    closeMark();
    await load();
  } catch (e) {
    actionError = errorMessage(e);
    render();
  }
}

async function takeBack(finding: Finding): Promise<void> {
  userAction();
  const accepted = finding.accepted;
  const target = accepted?.rule === "path" ? { path: accepted.path } : { id: finding.id };
  try {
    await call("revoke", target);
    await load();
  } catch (e) {
    actionError = errorMessage(e);
    render();
  }
}

function closeMark(): void {
  marking = null;
  reason = "";
  wholeFolder = false;
  render();
}

const markActions: MarkActions = {
  setWholeFolder: (whole) => {
    wholeFolder = whole;
    render();
  },
  setReason: (value) => {
    const was = reason.trim() === "";
    reason = value;
    if (was !== (reason.trim() === "")) render();
  },
  confirm: () => {
    if (marking) void mark(marking);
  },
  close: closeMark,
};

const ui = (): Ui => ({
  w,
  loading,
  openScans,
  section,
  showSafe,
  allNotes,
  run: (id) => {
    userAction();
    void load({ start: [id] });
  },
  stop: (ids) => void stop(ids),
  runAll: () => {
    userAction();
    void load({}, "runAll");
  },
  scanAgain: () => {
    userAction();
    void load({ refresh: true });
  },
  toggleScan: (id) => {
    if (!openScans.delete(id)) openScans.add(id);
    render();
  },
  setSection: (next) => {
    section = next;
    render();
  },
  setShowSafe: (show) => {
    showSafe = show;
    render();
  },
  toggleNotes: () => {
    allNotes = !allNotes;
    render();
  },
  startMark: (finding) => {
    userAction();
    marking = finding;
    reason = "";
    wholeFolder = false;
    render();
  },
  takeBack: (finding) => void takeBack(finding),
  askConsent: () => {
    consent = true;
    render();
  },
});

/** The left column: the checks, the image, the scanners. */
function leftColumn(u: Ui): Child {
  const scans = answer?.scans ?? [];
  const { byScan } = splitNotes(answer?.notes ?? [], scans);
  const items: Child[] = [el("ui-heading", { level: 3 }, [w.t("scannersHeading")]), el("ui-text", { size: "small" }, [w.t("scannersIntro")])];
  if (answer) items.push(...checksLine(u, answer.checks));
  if (answer?.image) items.push(imageLine(u, answer.image));
  for (const scan of scans) items.push(scannerRow(u, scan, byScan.get(scan.id) ?? []));
  items.push(el("ui-text", { size: "small" }, [w.t("scannersOutro")]));
  return el("ui-stack", { gap: 3, pad: 3 }, items);
}

/** The right column: the errors, the notes, the section chips and the findings of the chosen section. */
function rightColumn(u: Ui): Child {
  const findings = answer?.findings ?? [];
  const { rest } = splitNotes(answer?.notes ?? [], answer?.scans ?? []);
  const items: Child[] = [];
  for (const error of [actionError, readError]) if (error) items.push(el("ui-text", { tone: "danger" }, [error]));
  items.push(...notesBlock(u, groupNotes(rest), NOTES_VISIBLE), sectionBar(u, findings));
  const shown = findings.filter((f) => sectionOf(f.kind) === section && (showSafe || !f.accepted));
  if (answer === null && !readError) items.push(el("ui-spinner", { label: w.t("readingRepository") }));
  else if (shown.length === 0) items.push(el("ui-empty", { title: w.t("emptyTitle"), text: w.t("emptyText") }));
  else items.push(...shown.flatMap((f, index) => (index > 0 ? [el("ui-divider", {}), findingRow(u, f)] : [findingRow(u, f)])));
  if (answer?.truncated) items.push(el("ui-text", { size: "small" }, [w.t("checksTruncated")]));
  return el("ui-stack", { gap: 2, pad: 3 }, items);
}

function dialogRecords(): MutationRecord[] {
  if (marking) {
    const finding = marking;
    return dialog.showDrawn(["mark", w.locale, finding.id], () => markDialog(w, finding, markActions), { wholeFolder, hasReason: reason.trim() !== "" });
  }
  if (consent) {
    return dialog.show(["consent", w.locale], () =>
      consentDialog(w, () => {
        consent = false;
        render();
      }),
    );
  }
  return dialog.show(["none"], () => null);
}

/** Sends what changed since the last draw: each region is drawn again only when its key changed. */
function render(): void {
  if (!built) return;
  const u = ui();
  const records: MutationRecord[] = [
    ...head.show([w.locale, statesVersion, loading], () => headRow(u, answer?.scans ?? [])),
    ...left.show([w.locale, statesVersion, findingsVersion, loading, [...openScans].join()], () => leftColumn(u)),
    ...right.show([w.locale, findingsVersion, section, showSafe, allNotes, readError, actionError, answer === null], () => rightColumn(u)),
    ...dialogRecords(),
    ...direction.set(size === "compact" ? "column" : "row"),
    ...labels.layout.set(w.t("layout")),
    ...labels.scanners.set(w.t("scannersPane")),
    ...labels.findings.set(w.t("findingsPane")),
  ];
  if (records.length > 0) send(...records);
}

/** Builds the page once; `render` fills it. */
function build(): void {
  // The header pads itself; each pane pads its own column.
  send(insert(ROOT_ID, 0, el("ui-stack", { gap: 0 }, [head.node, splitter, dialog.node])));
  built = true;
}

function takeEnvironment(): void {
  const env = environment();
  if (!env) return;
  w = strings(env.locale);
  size = env.size;
}

onInit(async () => {
  takeEnvironment();
  build();
  render();
  await load();
});

// A new locale redraws every region in its words (their keys hold it); a new size turns the splitter.
onEnvironmentChange(() => {
  takeEnvironment();
  render();
});

// Idle, the poller is stopped and would not read on being shown: read again then.
onVisibilityChange((visible) => {
  if (visible && !poll.running) void load();
});

onDispose(() => {
  poll.stop();
});

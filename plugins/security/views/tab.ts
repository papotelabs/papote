// The Security tab (wiki: Security plugin › The tab; mockup papote/dev#dev-security), run by the
// shell in a Web Worker. Left, a compact list as in Settings › Plugins: All scanners, the built-in
// leak checks and each scanner, with its state and the count of its open findings (scanners.ts).
// Selecting a row filters the right side to it. Right, on top, what the selected row says of
// itself: its head with Run, Stop or Turn on (TruffleHog asks first: it sends secrets to their
// providers), what runs, its errors and warnings (status.ts), its notes; then its
// findings in four sections. Each finding names where it is (never a value), what found it, and
// offers Open in Files, Mark safe… (a reason is required) or Take back.
//
// The page is built once and its parts are replaced alone (`Region`), so a poll never resets the
// person's scroll in the other pane, nor the Mark safe dialog they are typing in. While anything
// runs (a scanner, the image's build, the backend's checks) the tab polls `scans`, which carries
// the states alone, and reads the findings again only when a result changed.

import { LiveProp, ROOT_ID, Region, call, el, environment, errorMessage, insert, onDispose, onEnvironmentChange, onInit, onVisibilityChange, poller, send, type Child, type MutationRecord, type ViewSize } from "@papote/plugin/view";
import { ALL, BUILTIN, asAnswer, asStates, busy, folderOf, inScope, openCounts, resultKey, sectionOf, type Answer, type Finding, type Section, type States } from "./model.ts";
import { consentDialog, findingRow, headRow, markDialog, sectionBar, type MarkActions, type Ui } from "./parts.ts";
import { scannerList } from "./scanners.ts";
import { scopeStatus } from "./status.ts";
import { strings, type SecurityWords } from "./strings.ts";

const POLL_MS = 10_000;

let w: SecurityWords = strings("en");
let size: ViewSize = "regular";
let answer: Answer | null = null;
/** Why the last read failed; cleared by the next answer. */
let readError: string | null = null;
/** Why the person's last action (Stop, Mark safe, Take back) failed; kept until their next action. */
let actionError: string | null = null;
/** The selected row of the list: ALL, BUILTIN or a scanner's id. */
let scope: string = ALL;
let section: Section = "secrets";
let showSafe = false;
let loading = false;
let marking: Finding | null = null;
let reason = "";
let wholeFolder = false;
let consent = false;
/** Whether a scanner's notes are unfolded, by `<scope>:<scanner>`, once the person folded or unfolded them. */
const notesOpen = new Map<string, boolean>();
let allNotes = false;
/** Bumped when the findings, or the states, change: what the regions are keyed by. */
let findingsVersion = 0;
let statesVersion = 0;
let statesJson = "";

// The page: built once, each region replaced alone.
const head = new Region();
const left = new Region({ gap: 0, pad: 2 });
const status = new Region();
const found = new Region();
const dialog = new Region();
const leftScroll = el("ui-scroll", { label: "" }, [left.node]);
const rightScroll = el("ui-scroll", { label: "" }, [el("ui-stack", { gap: 3, pad: 3 }, [status.node, found.node])]);
const splitter = el("ui-splitter", { label: "", value: 28, min: 18, max: 50, direction: "row" }, [leftScroll, rightScroll]);
const direction = new LiveProp(splitter, "direction");
const minShare = new LiveProp(splitter, "min");

/**
 * The list's least share by size: compact stacks it on the findings; regular, which starts at
 * 768 px (less with a smaller root font), keeps it at least about 240 px wide so a row's name and
 * its badges never squeeze or clip.
 */
const MIN_SHARE: Record<ViewSize, number> = { compact: 18, regular: 32, wide: 18 };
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

/** The selected row, or All scanners while the scanner it names is not in the answer. */
function currentScope(): string {
  if (scope === ALL || scope === BUILTIN || !answer) return scope;
  return answer.scans.some((s) => s.id === scope) ? scope : ALL;
}

const ui = (): Ui => ({
  w,
  loading,
  scope: currentScope(),
  section,
  showSafe,
  allNotes,
  notesOpen,
  select: (next) => {
    scope = next;
    render();
  },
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
  // The shell already shows the fold: kept for the next draw, nothing to send.
  setNotesOpen: (key, open) => {
    notesOpen.set(key, open);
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

/** The findings of the selected row: the section chips, then those of the chosen section. */
function findingsPart(u: Ui): Child {
  const findings = (answer?.findings ?? []).filter((f) => inScope(f, u.scope));
  const items: Child[] = [sectionBar(u, findings)];
  const shown = findings.filter((f) => sectionOf(f.kind) === section && (showSafe || !f.accepted));
  if (answer === null && !readError) items.push(el("ui-spinner", { label: w.t("readingRepository") }));
  else if (shown.length === 0) items.push(el("ui-empty", { title: w.t("emptyTitle"), text: w.t("emptyText") }));
  else items.push(...shown.flatMap((f, index) => (index > 0 ? [el("ui-divider", {}), findingRow(u, f)] : [findingRow(u, f)])));
  if (answer?.truncated) items.push(el("ui-text", { size: "small" }, [w.t("checksTruncated")]));
  return el("ui-stack", { gap: 2 }, items);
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
  const errors = [actionError, readError].filter((e): e is string => e !== null);
  const list = { scans: answer?.scans ?? [], checks: answer?.checks ?? null, counts: openCounts(answer?.findings ?? []) };
  const records: MutationRecord[] = [
    ...head.show([w.locale, statesVersion, loading], () => headRow(u, answer?.scans ?? [])),
    // The list stays while only the selection changes, so the row moved to keeps the focus.
    ...left.showDrawn([w.locale, statesVersion, findingsVersion], () => scannerList(u, list), u.scope),
    ...status.show([w.locale, statesVersion, findingsVersion, u.scope, loading, allNotes, readError, actionError], () => scopeStatus(u, answer, errors)),
    ...found.show([w.locale, findingsVersion, u.scope, section, showSafe, answer === null, readError === null], () => findingsPart(u)),
    ...dialogRecords(),
    ...direction.set(size === "compact" ? "column" : "row"),
    ...minShare.set(MIN_SHARE[size]),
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

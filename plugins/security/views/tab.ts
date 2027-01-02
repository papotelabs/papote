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
// the states alone, and reads the findings again only when a result changed. A failed read or
// action is a toast (failures.ts), never a callout in the layout.
//
// What the person left comes back as left: the row selected and the section are the address
// (`?scanner=<id>&section=<section>`, the defaults left out); "Show marked safe", the notes' folds
// and the Mark safe dialog with its reason are kept (kept.ts); the splitter and both scroll boxes
// are kept by the shell (`keep`).

import { ROOT_ID, ReadTeller, Region, call, el, environment, errorMessage, insert, keptState, navigate, onContext, onDispose, onEnvironmentChange, onInit, onVisibilityChange, poller, remove, send, type Child, type ElementNode, type MutationRecord, type ViewSize } from "@papote/plugin/view";
import { TOAST, tabTellers } from "./failures.ts";
import { keptAllNotes, keptMark, keptNotes, keptShowSafe } from "./kept.ts";
import { ALL, BUILTIN, asAnswer, asStates, busy, folderOf, inScope, offAndEmpty, openCounts, resultKey, sectionOf, type Answer, type Finding, type Section, type States } from "./model.ts";
import { consentDialog, findingRow, headRow, markDialog, sectionBar, settingOf, type MarkActions, type Ui } from "./parts.ts";
import { scannerActions, scannerList, scannerSelect } from "./scanners.ts";
import { scopeStatus } from "./status.ts";
import { strings, type SecurityWords } from "./strings.ts";
import { emptyState } from "./unchecked.ts";

const POLL_MS = 10_000;

let w: SecurityWords = strings("en");
let size: ViewSize = "regular";
let answer: Answer | null = null;
/** Whether the last read failed (told in a toast, once); cleared by the next answer. */
let readFailed = false;
const reads = new ReadTeller(TOAST.read);
/** The selected row of the list: ALL, BUILTIN or a scanner's id. */
let scope: string = ALL;
let section: Section = "secrets";
let showSafe = false;
let loading = false;
let marking: Finding | null = null;
let reason = "";
let wholeFolder = false;
/** The mark being written, and why the last one was refused: the dialog's `busy` and `error`. */
let markBusy = false;
let markError: string | null = null;
let consent = false;
let allNotes = false;
/** The Mark safe dialog left open was looked for in the first answer. */
let markRestored = false;
const SECTIONS: readonly Section[] = ["secrets", "dependencies", "code", "infrastructure"];
/** Bumped when the findings, or the states, change: what the regions are keyed by. */
let findingsVersion = 0;
let statesVersion = 0;
let statesJson = "";

// The page: the header, the body (built again when the size or the locale changes) and the dialog;
// each region is replaced alone.
const head = new Region();
const dialog = new Region();
let left = new Region();
let status = new Region();
let found = new Region();
let root: ElementNode | null = null;
/** What the body drawn was built for: its shape and locale; empty before the first. */
let bodyKey = "";

/**
 * The body by size. Regular and wide: the list beside the findings, at regular (which starts at
 * 768 px) at least about 240 px wide so a row's name and badges never squeeze. Compact: the list
 * is no pane (stacked, it got a quarter of the height and showed two rows of nine) but one select
 * at the top of the findings' own scroll.
 */
function buildBody(): ElementNode {
  const compact = size === "compact";
  left = new Region(compact ? { gap: 0 } : { gap: 0, pad: 2 });
  status = new Region();
  found = new Region();
  const right = el("ui-scroll", { label: w.t("findingsPane"), keep: "findings" }, [el("ui-stack", { gap: 3, pad: 3 }, [...(compact ? [left.node] : []), status.node, found.node])]);
  if (compact) return right;
  return el("ui-splitter", { label: w.t("layout"), value: 28, min: size === "wide" ? 18 : 32, max: 50, direction: "row", keep: "layout" }, [el("ui-scroll", { label: w.t("scannersPane"), keep: "scanners" }, [left.node]), right]);
}

/** The records that put the body of the size and locale in place, between the header and the dialog. */
function bodyRecords(page: ElementNode): MutationRecord[] {
  const key = `${size}:${w.locale}`;
  if (key === bodyKey) return [];
  const records = bodyKey === "" ? [] : [remove(page, 1)];
  bodyKey = key;
  return [...records, insert(page, 1, buildBody())];
}

/** What the next read asks: a handler and its arguments, or null for the poll of `scans`. */
let request: { handler: string; args: Record<string, unknown> } | null = null;

/** What a read brought: a whole answer, or the states alone. */
type Read = { full: Answer } | { states: States };

/** Retry as the tellers take it: reads the findings again. */
const retry = () => tabTellers.again(w, () => void load());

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
    readFailed = false;
    reads.end(null, false, retry());
    if ("full" in got) {
      answer = got.full;
      findingsVersion += 1;
      if (!markRestored) restoreMark();
    } else if (answer) {
      // The image is absent once its build ended: it goes with the old states.
      const { image: _ended, ...kept } = answer;
      answer = { ...kept, ...got.states };
    }
    if (answer) noteStates(answer);
    render();
    if (request === null && answer && !busy(answer)) poll.stop();
  },
  // Told in a toast: at once when the person asked for the read, else only when the failure is new.
  // What was read before stays on screen.
  onError: (e) => {
    const asked = loading;
    loading = false;
    readFailed = true;
    reads.end(w.t("readFailed", { reason: errorMessage(e) }), asked, retry());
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
  try {
    await call("stop", scanners ? { scanners } : {});
  } catch (e) {
    tabTellers.tell(w, TOAST.action, w.t("stopFailed", { reason: errorMessage(e) }));
  }
  await load();
}

/** Writes the mark: the dialog is busy meanwhile, and a refusal is its error, the form kept open with what was typed. */
async function mark(finding: Finding): Promise<void> {
  if (markBusy || reason.trim() === "") return;
  const target = wholeFolder ? { path: folderOf(finding.path) } : { id: finding.id, path: finding.path, what: finding.what };
  markBusy = true;
  markError = null;
  render();
  try {
    await call("allow", { ...target, reason: reason.trim() });
  } catch (e) {
    markBusy = false;
    markError = errorMessage(e);
    render();
    return;
  }
  closeMark();
  await load();
}

async function takeBack(finding: Finding): Promise<void> {
  const accepted = finding.accepted;
  const target = accepted?.rule === "path" ? { path: accepted.path } : { id: finding.id };
  try {
    await call("revoke", target);
    await load();
  } catch (e) {
    tabTellers.tell(w, TOAST.action, w.t("takeBackFailed", { reason: errorMessage(e) }));
  }
}

/** The dialog goes (marked, cancelled, closed): what was typed in it is no longer kept. */
function closeMark(): void {
  marking = null;
  reason = "";
  wholeFolder = false;
  markBusy = false;
  markError = null;
  keptMark.clear();
  render();
}

/** Keeps the dialog open, on its finding, with what is typed and the choice. */
function keepMark(): void {
  if (marking) keptMark.set({ finding: marking.id, reason, wholeFolder });
}

/** Opens the dialog left open, as it was, on its finding; one no longer listed, or marked since, is dropped. */
function restoreMark(): void {
  markRestored = true;
  const draft = keptMark.get();
  if (!draft || !answer || marking) return;
  const finding = answer.findings.find((f) => f.id === draft.finding && !f.accepted);
  if (!finding) return keptMark.clear();
  marking = finding;
  reason = draft.reason;
  wholeFolder = draft.wholeFolder;
}

const markActions: MarkActions = {
  setWholeFolder: (whole) => {
    wholeFolder = whole;
    keepMark();
    render();
  },
  // The field is the shell's: only whether the form can be sent is drawn, never the text again.
  setReason: (value) => {
    const was = reason.trim() === "";
    reason = value;
    keepMark();
    if (was !== (reason.trim() === "")) render();
  },
  confirm: () => {
    if (marking) void mark(marking);
  },
  close: closeMark,
};

/** Says in the address the row selected and the section shown; the defaults (All scanners, Secrets) are left out. */
function address(): void {
  const query: Record<string, string> = {};
  if (scope !== ALL) query.scanner = scope;
  if (section !== "secrets") query.section = section;
  navigate({ query });
}

/** The row and the section the address names, checked: anything else is the default. */
function useAddress(context: unknown): void {
  const c = typeof context === "object" && context !== null ? (context as { query?: unknown }) : {};
  const q = typeof c.query === "object" && c.query !== null ? (c.query as Record<string, unknown>) : {};
  scope = typeof q.scanner === "string" && q.scanner !== "" ? q.scanner : ALL;
  section = SECTIONS.find((s) => s === q.section) ?? "secrets";
}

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
  notesOpen: keptNotes,
  nameOf: (source) => (source === BUILTIN ? w.t("sourceBuiltin") : (answer?.scans.find((s) => s.id === source)?.label ?? source)),
  select: (next) => {
    scope = next;
    address();
    render();
  },
  run: (id) => void load({ start: [id] }),
  stop: (ids) => void stop(ids),
  runAll: () => void load({}, "runAll"),
  scanAgain: () => void load({ refresh: true }),
  // The shell already shows the fold: kept for the next draw, nothing to send.
  setNotesOpen: (key, open) => {
    keptNotes.set(key, open);
  },
  setSection: (next) => {
    section = next;
    address();
    render();
  },
  setShowSafe: (show) => {
    showSafe = show;
    keptShowSafe.set(show);
    render();
  },
  toggleNotes: () => {
    allNotes = !allNotes;
    keptAllNotes.set(allNotes);
    render();
  },
  startMark: (finding) => {
    marking = finding;
    reason = "";
    wholeFolder = false;
    keepMark();
    render();
  },
  takeBack: (finding) => void takeBack(finding),
  askConsent: () => {
    consent = true;
    render();
  },
});

/**
 * The findings of the selected row: the section chips, then those of the chosen section. Before
 * the first answer, the reading state or "Findings not loaded" with Retry; for a scanner that is
 * off with nothing listed, that it is off and has not looked, with the one way to turn it on.
 */
function findingsPart(u: Ui): Child {
  if (answer === null) {
    if (readFailed) return tabTellers.notLoadedPage(w, "findingsNotLoaded", () => void load());
    return el("ui-empty", { title: w.t("readingRepository") }, [el("ui-spinner", { label: w.t("readingRepository") })]);
  }
  const off = offAndEmpty(answer, u.scope);
  if (off) return el("ui-empty", { title: w.t("offTitle", { scanner: off.label }), text: w.t("offText"), icon: "shield" }, scannerActions(u, off));
  const findings = answer.findings.filter((f) => inScope(f, u.scope));
  const items: Child[] = [sectionBar(u, findings, answer)];
  const shown = findings.filter((f) => sectionOf(f.kind) === section && (showSafe || !f.accepted));
  // "Nothing found here" only once what could have found something read the repository as it is now.
  if (shown.length === 0) items.push(emptyState(u, answer));
  else items.push(...shown.flatMap((f, index) => (index > 0 ? [el("ui-divider", {}), findingRow(u, f)] : [findingRow(u, f)])));
  if (answer.truncated) items.push(el("ui-text", { size: "small" }, [w.t("checksTruncated")]));
  return el("ui-stack", { gap: 2 }, items);
}

function dialogRecords(): MutationRecord[] {
  if (marking) {
    const finding = marking;
    const state = { wholeFolder, hasReason: reason.trim() !== "", busy: markBusy, error: markError };
    return dialog.showDrawn(["mark", w.locale, finding.id], () => markDialog(w, finding, markActions, reason), state);
  }
  if (consent) {
    const close = (): void => {
      consent = false;
      render();
    };
    return dialog.show(["consent", w.locale], () =>
      consentDialog(w, {
        open: () => {
          navigate(settingOf("trufflehog"));
          close();
        },
        close,
      }),
    );
  }
  return dialog.show(["none"], () => null);
}

/** Sends what changed since the last draw: each region is drawn again only when its key changed. */
function render(): void {
  if (!root) return;
  const u = ui();
  const compact = size === "compact";
  const list = { scans: answer?.scans ?? [], checks: answer?.checks ?? null, counts: openCounts(answer?.findings ?? []) };
  const records: MutationRecord[] = [
    // First: it makes the regions the next lines fill.
    ...bodyRecords(root),
    ...head.show([w.locale, statesVersion, loading], () => headRow(u, answer?.scans ?? [])),
    // The list (a select when compact) stays while only the selection changes, so it keeps the focus.
    ...left.showDrawn([w.locale, statesVersion, findingsVersion], () => (compact ? scannerSelect(u, list) : scannerList(u, list)), u.scope),
    // The section and the safe ones shown too: under All scanners it says what was not read of the findings listed.
    ...status.show([w.locale, statesVersion, findingsVersion, u.scope, loading, allNotes, section, showSafe], () => scopeStatus(u, answer)),
    // `loading` too: the empty state's Scan again is disabled while a read the person asked for is pending.
    ...found.show([w.locale, findingsVersion, u.scope, section, showSafe, answer === null, readFailed, loading], () => findingsPart(u)),
    ...dialogRecords(),
  ];
  if (records.length > 0) send(...records);
}

/** Builds the page once; `render` fills it. */
function build(): void {
  // The header pads itself; each pane pads its own column.
  root = el("ui-stack", { gap: 0 }, [head.node, dialog.node]);
  send(insert(ROOT_ID, 0, root));
}

function takeEnvironment(): void {
  const env = environment();
  if (!env) return;
  w = strings(env.locale);
  size = env.size;
}

onInit(async (context) => {
  takeEnvironment();
  // What the person left, and the row and section the address names, before the first draw.
  await keptState().load();
  showSafe = keptShowSafe.get();
  allNotes = keptAllNotes.get();
  useAddress(context);
  if (!root) build();
  render();
  await load();
});

// Back, Forward or a link: the row and the section the address names.
onContext((context) => {
  useAddress(context);
  render();
});

// A new locale or size builds the body again in its words and shape; the header and an open dialog stay.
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

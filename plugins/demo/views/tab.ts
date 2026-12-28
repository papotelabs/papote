// The Dice tab's view. The shell runs it in a Web Worker: it cannot touch the page. It builds a
// tree of Papote's `ui-*` components, sends it to the shell, which draws it, and hears back the
// person's clicks. Like every tab, it opens with one `ui-page-header`: its title, a line on what it
// does, and its action (Roll) in the header's `ui-page-toolbar`. It reaches the backend only by calling a handler by name (`call`), and hears
// from it through notices (`onViewEvent`): after every roll, the Assistant's too, the backend sends
// `rolled` with the history, and the tab redraws from it without a call. Its Sandbox buttons
// ask the backend, a WebAssembly component, to try file accesses: the runner reports each one,
// allowed or refused, in the workspace's Activity pane. In a narrow slot (the size class
// `compact`) the Sandbox buttons stack in a column; resizing the slot relays them out live.
// Its words come from `strings.ts`, in the locale `init` gives (numbers and plurals included);
// when the locale changes, the page is built again in the new one. A failed call is a danger toast
// (`fail`, `ReadTeller`), never red text in the layout; rolls never read say "Rolls not loaded"
// with Retry (`notLoaded`). Its last section places the demo's own widget with a `ui-slot`.
// Bundled into dist/views/tab.js by `pnpm build` (plugin.json names that file).

import {
  ROOT_ID, ReadTeller, call, el, fail, insert, notLoaded, onEnvironmentChange, onInit, onViewEvent, remove, send, setProp, setText, text,
  type ElementNode, type MutationRecord, type ToolbarItem, type ViewSize,
} from "@papote/plugin/view";
import { ROLLED, type History, type Probe, type ProbeName, type Roll } from "../shared/types.ts";
import { isHistory, isProbe } from "./checks.ts";
import { diceText, whyPlain } from "./faces.ts";
import { reason } from "./reason.ts";
import { strings, type Key, type Strings } from "./strings.ts";

let s: Strings = strings("en");
let compact = false;
let probing = false;
/** The last history drawn, to draw again when the page is built anew. */
let last: History | null = null;
/** The first read failed: the rolls' place says so, with Retry. */
let unread = false;
let page: ReturnType<typeof build> | null = null;
const rollsRead = new ReadTeller("demo-tab-rolls");

/** The words of each probe's outcome, by what was tried and whether it was allowed. */
const PROBE_WORDS: Record<ProbeName, { allowed: Key; refused: Key }> = {
  "read-workspace": { allowed: "probeReadAllowed", refused: "probeReadRefused" },
  "write-workspace": { allowed: "probeWriteAllowed", refused: "probeWriteRefused" },
  "leave-sandbox": { allowed: "probeLeaveAllowed", refused: "probeLeaveRefused" },
};

/** What a probe's answer says, in the view's words: the backend's own message is not shown. */
function probeText(answer: Probe): string {
  return s.t(PROBE_WORDS[answer.what][answer.allowed ? "allowed" : "refused"], { path: answer.path });
}

/** The Sandbox buttons, enabled or not. */
function makeProbeButtons() {
  const button = (what: ProbeName, label: string, icon: string) =>
    el("ui-button", probing ? { icon, disabled: true } : { icon }, [label], { press: () => probe(what) });
  return [
    button("read-workspace", s.t("readWorkspace"), "folder-open"),
    button("write-workspace", s.t("writeWorkspace"), "file-pen"),
    button("leave-sandbox", s.t("leaveSandbox"), "log-out"),
  ];
}

/** The Sandbox buttons: a wrapping row, or a column when the slot is `compact`. */
const probeGroupFor = (buttons: ReturnType<typeof makeProbeButtons>) =>
  compact ? el("ui-stack", { gap: 2, align: "start" }, buttons) : el("ui-row", { gap: 2, wrap: true }, buttons);

/** The header's one action, Roll, disabled while a roll runs. A toolbar item's state is in `items`: sent again to change it. */
const rollItems = (rolling: boolean): ToolbarItem[] => [{ key: "roll", label: s.t("roll"), icon: "dices", tone: "primary", ...(rolling ? { disabled: true } : {}) }];

/** The page, in the current words, and the nodes that change after it is drawn. */
function build() {
  const toolbar = el("ui-page-toolbar", { label: s.t("diceActions"), overflowLabel: s.t("moreActions"), items: rollItems(false) }, [], { press: () => roll() });
  /** The rolls: reading, not loaded, the empty state, or the summary and the last rolls. */
  const rollsBox = el("ui-stack", { gap: 3 }, [rollsView()]);
  const probeOutcome = text("");
  const probeLine = el("ui-text", {}, [probeOutcome]);
  const probeButtons = makeProbeButtons();
  const probeGroup = probeGroupFor(probeButtons);
  const body = el("ui-stack", { gap: 3, pad: 3 }, [
    rollsBox,
    el("ui-divider", {}),
    // The page's sections: headings of level 3, under the header's title (level 2 in a tab).
    el("ui-heading", { level: 3 }, [s.t("sandbox")]),
    el("ui-text", { emphasis: "low" }, [s.t("sandboxText")]),
    probeGroup,
    probeLine,
    el("ui-divider", {}),
    el("ui-heading", { level: 3 }, [s.t("widgetHeading")]),
    el("ui-text", { emphasis: "low" }, [s.t("widgetText")]),
    // The demo's own widget, placed as any plugin's view may place one, with the context its offer declares.
    el("ui-slot", { slot: "shell.widget", contribution: "demo.lastroll", context: { label: s.t("widgetLabel") }, fallback: s.t("widgetUnavailable") }),
  ]);
  // The page header: the title and what the tab does; its action, Roll, in a `ui-page-toolbar`. The
  // body below pads itself: the header has its own padding and divider.
  const root = el("ui-stack", { gap: 0 }, [
    el("ui-page-header", { title: s.t("title"), icon: "dices", meta: s.t("intro", { tool: "demo.roll_dice" }) }, [toolbar]),
    body,
  ]);
  return {
    root, body, toolbar, rollsBox, probeOutcome, probeLine, probeButtons, probeGroup,
    /** `rollsBox` shows "Rolls not loaded". */
    notLoaded: notLoadedNow(),
    /** Where the Sandbox buttons sit in `body`. */
    probeIndex: body.children.indexOf(probeGroup),
  };
}

/** Builds the page in the current words and puts it in place of the one shown, if any. */
function drawPage(): MutationRecord[] {
  const out: MutationRecord[] = page ? [remove(ROOT_ID, 0)] : [];
  page = build();
  out.push(insert(ROOT_ID, 0, page.root));
  return out;
}

/** Lays out again what depends on the size class: the records to send, none when nothing changes. */
function layout(size: ViewSize): MutationRecord[] {
  const next = size === "compact";
  if (next === compact || !page) return [];
  compact = next;
  page.probeButtons = makeProbeButtons();
  page.probeGroup = probeGroupFor(page.probeButtons);
  return [remove(page.body, page.probeIndex), insert(page.body, page.probeIndex, page.probeGroup)];
}

/** The last rolls as a table, newest first, with why the dice show plain numbers when they do. */
function recentView(recent: Roll[]): ElementNode {
  const columns = [{ label: s.t("colDice") }, { label: s.t("colRolls") }, { label: s.t("colTotal"), align: "end" as const }];
  const rows = recent.map((r) => el("ui-table-row", {}, [
    s.t("dice", { count: r.count, sides: r.sides }),
    diceText(s, r),
    s.count(r.total),
  ]));
  const table = el("ui-scroll", { label: s.t("lastRolls") }, [el("ui-table", { label: s.t("lastRolls"), columns }, rows)]);
  // The newest roll's reason stands for the others: dice-faces is missing or failing for all of them.
  const why = recent[0] ? whyPlain(s, recent[0]) : null;
  return why ? el("ui-stack", { gap: 2 }, [el("ui-text", { emphasis: "low", size: "small" }, [why]), table]) : table;
}

/**
 * Two cards of the same width: how many rolls in this workspace, and the last one with its dice as
 * the hint. They match in height while each hint holds on one line; a hint that wraps makes its card taller.
 */
function summary(history: History, newest: Roll): ElementNode {
  const card = (stat: ElementNode) => el("ui-grid-cell", { columns: 1 }, [stat]);
  const max = newest.count * newest.sides;
  return el("ui-grid", { columns: 2, gap: 3 }, [
    card(el("ui-stat", { label: s.t("rolls"), value: s.count(history.count), hint: s.t("rollsHint") })),
    card(el("ui-stat", { label: s.t("lastRoll"), value: s.t("totalOf", { total: newest.total, max }), hint: diceText(s, newest) })),
  ]);
}

/** What the rolls' place shows now: reading, not loaded, the empty state, or the summary and the last rolls. */
function rollsView(): ElementNode {
  if (last === null) {
    if (unread) return notLoaded(s.t("rollsNotLoaded"), { label: s.t("retry"), run: () => void readRolls(true) });
    return el("ui-empty", { title: s.t("readingRolls") }, [el("ui-spinner", { label: s.t("readingRolls") })]);
  }
  const newest = last.recent[0];
  if (!newest) return el("ui-empty", { title: s.t("emptyTitle"), text: s.t("emptyText"), icon: "dices" });
  return el("ui-stack", { gap: 3 }, [summary(last, newest), el("ui-heading", { level: 3 }, [s.t("lastRolls")]), recentView(last.recent)]);
}

/** Whether the rolls' place says "Rolls not loaded". */
const notLoadedNow = (): boolean => last === null && unread;

/**
 * Draws the rolls' place again from what was read. A "not loaded" that stays so is left as it is,
 * so a Retry that fails again keeps the focus.
 */
function draw(history: History | null = last): void {
  last = history;
  if (!page) return;
  const notLoadedNext = notLoadedNow();
  if (notLoadedNext && page.notLoaded) return;
  page.notLoaded = notLoadedNext;
  send(remove(page.rollsBox, 0), insert(page.rollsBox, 0, rollsView()));
}

/**
 * Reads the history from the backend, its answer checked like any input, and draws it. A failure
 * is a toast, told again only when new or asked (Retry); the rolls already shown stay.
 */
async function readRolls(asked: boolean): Promise<void> {
  let failure: string | null = null;
  try {
    const history = await call<unknown>("history");
    if (!isHistory(history)) throw new Error(s.t("backendOther"));
    last = history;
  } catch (error) {
    failure = s.t("readFailed", { reason: reason(error) });
  }
  rollsRead.end(failure, asked, { label: s.t("retry"), run: () => void readRolls(true) });
  unread = last === null;
  draw();
}

async function roll(): Promise<void> {
  const p = page;
  if (!p) return;
  send(setProp(p.toolbar, "items", rollItems(true)));
  try {
    // No refresh: the backend's `rolled` notice redraws the tab, as for the Assistant's rolls.
    await call<Roll>("roll", { count: 2, sides: 6 });
  } catch (error) {
    fail(s.t("rollFailed", { reason: reason(error) }), { id: "demo-tab-roll" });
  } finally {
    // The page may have been built again during the call: its nodes are gone, so write only to the page shown.
    if (page === p) send(setProp(p.toolbar, "items", rollItems(false)));
  }
}

/** Asks the backend to try one access, and shows what happened; a call that failed is a toast. */
async function probe(what: ProbeName): Promise<void> {
  const p = page;
  if (!p) return;
  probing = true;
  send(...p.probeButtons.map((b) => setProp(b, "disabled", true)), setText(p.probeOutcome, ""));
  try {
    const answer = await call<unknown>("probe", { what });
    if (!isProbe(answer)) throw new Error(s.t("probeOther"));
    if (page === p) send(setProp(p.probeLine, "tone", answer.allowed ? "success" : "warning"), setText(p.probeOutcome, probeText(answer)));
  } catch (error) {
    fail(s.t("probeFailed", { reason: reason(error) }), { id: "demo-tab-probe" });
  } finally {
    probing = false;
    // A page built during the call has its buttons disabled (`probing`): enable the ones shown, never the removed ones.
    if (page) send(...page.probeButtons.map((b) => setProp(b, "disabled", null)));
  }
}

// A roll happened, here or in a conversation: the history it carries is enough to redraw. Data
// of another shape is read again with a call.
onViewEvent(ROLLED, async (data) => {
  if (isHistory(data)) draw(data);
  else await readRolls(false);
});

// The slot was resized, or the language changed: the same page laid out again, or built again
// in the new words with the rolls it showed.
onEnvironmentChange(({ size, locale }, changed) => {
  if (changed.includes("locale")) {
    s = strings(locale);
    send(...drawPage());
  }
  send(...layout(size));
});

// The shell is ready: draw, then fill in from the backend. Rolls made before the tab opened are
// not replayed as notices: `history` gives them.
onInit(async (_context, init) => {
  s = strings(init.locale);
  compact = init.size === "compact";
  send(...drawPage());
  await readRolls(false);
});

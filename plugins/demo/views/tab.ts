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
// when the locale changes, the page is built again in the new one.
// Bundled into dist/views/tab.js by `pnpm build` (plugin.json names that file).

import {
  ROOT_ID, call, el, insert, onEnvironmentChange, onInit, onViewEvent, remove, send, setProp, setText, text,
  type MutationRecord, type ToolbarItem, type ViewSize,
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
let page: ReturnType<typeof build> | null = null;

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
  const count = el("ui-stat", { label: s.t("rolls"), value: s.t("probing") });
  const problem = text("");
  const lastTotal = el("ui-stat", { label: s.t("lastTotal"), value: s.t("probing") });
  const lastBar = el("ui-progress", { label: s.t("lastBar") });
  const toolbar = el("ui-page-toolbar", { label: s.t("diceActions"), overflowLabel: s.t("moreActions"), items: rollItems(false) }, [], { press: () => roll() });
  /** The last rolls: a table in a box that scrolls, or an empty state before the first roll. */
  const recentBox = el("ui-stack", { gap: 1 });
  const probeOutcome = text("");
  const probeLine = el("ui-text", {}, [probeOutcome]);
  const probeButtons = makeProbeButtons();
  const probeGroup = probeGroupFor(probeButtons);
  const summary = el("ui-grid", { columns: 3, gap: 3 }, [
    el("ui-grid-cell", { columns: 1 }, [count]),
    el("ui-grid-cell", { columns: 2 }, [lastTotal, lastBar]),
  ]);
  const body = el("ui-stack", { gap: 3, pad: 3 }, [
    // The demo's own widget, placed as any plugin's view may place one, with the context its offer declares.
    el("ui-slot", { slot: "shell.widget", contribution: "demo.lastroll", context: { label: s.t("widgetLabel") }, fallback: s.t("widgetUnavailable") }),
    summary,
    el("ui-text", { tone: "danger" }, [problem]),
    // The page's sections: headings of level 3, under the header's title (level 2 in a tab).
    el("ui-heading", { level: 3 }, [s.t("lastRolls")]),
    recentBox,
    el("ui-divider", {}),
    el("ui-heading", { level: 3 }, [s.t("sandbox")]),
    el("ui-text", { emphasis: "low" }, [s.t("sandboxText")]),
    probeGroup,
    probeLine,
  ]);
  // The page header: the title and what the tab does; its action, Roll, in a `ui-page-toolbar`. The
  // body below pads itself: the header has its own padding and divider.
  const root = el("ui-stack", { gap: 0 }, [
    el("ui-page-header", { title: s.t("title"), icon: "dices", meta: s.t("intro", { tool: "demo.roll_dice" }) }, [toolbar]),
    body,
  ]);
  return {
    root, body, count, problem, lastTotal, lastBar, toolbar, recentBox, probeOutcome, probeLine, probeButtons, probeGroup,
    /** Where the Sandbox buttons sit in `body`. */
    probeIndex: body.children.indexOf(probeGroup),
    /** Whether recentBox holds its one child yet. */
    recentShown: false,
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

/** The last rolls as a table, newest first, or the empty state when there is none. */
function recentView(recent: Roll[]) {
  if (recent.length === 0) {
    return el("ui-empty", { title: s.t("emptyTitle"), text: s.t("emptyText"), icon: "dices" });
  }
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

/** Redraws the count, the last roll and the last rolls, in one batch. */
function draw(history: History): void {
  last = history;
  if (!page) return;
  const p = page;
  const newest = history.recent[0];
  send(
    setProp(p.count, "value", s.plural("rollsSoFar", history.count)),
    setProp(p.lastTotal, "value", newest ? s.t("totalOf", { total: newest.total, max: newest.count * newest.sides }) : s.t("noneYet")),
    setProp(p.lastBar, "max", newest ? newest.count * newest.sides : null),
    setProp(p.lastBar, "value", newest ? newest.total : 0),
    ...(p.recentShown ? [remove(p.recentBox, 0)] : []),
    insert(p.recentBox, 0, recentView(history.recent)),
  );
  p.recentShown = true;
}

/** Reads the history from the backend and draws it. Its answer is checked like any input before drawing. */
async function refresh(): Promise<void> {
  const history = await call<unknown>("history");
  if (!isHistory(history)) throw new Error(s.t("backendOther"));
  draw(history);
}

async function roll(): Promise<void> {
  const p = page;
  if (!p) return;
  send(setProp(p.toolbar, "items", rollItems(true)), setText(p.problem, ""));
  try {
    // No refresh: the backend's `rolled` notice redraws the tab, as for the Assistant's rolls.
    await call<Roll>("roll", { count: 2, sides: 6 });
  } catch (error) {
    // The page may have been built again during the call: its nodes are gone, so write only to the page shown.
    if (page === p) send(setText(p.problem, s.t("rollFailed", { reason: reason(error) })));
  } finally {
    if (page === p) send(setProp(p.toolbar, "items", rollItems(false)));
  }
}

/** Asks the backend to try one access, and shows what happened. */
async function probe(what: ProbeName): Promise<void> {
  const p = page;
  if (!p) return;
  probing = true;
  send(...p.probeButtons.map((b) => setProp(b, "disabled", true)), setText(p.probeOutcome, s.t("probing")));
  try {
    const answer = await call<unknown>("probe", { what });
    if (!isProbe(answer)) throw new Error(s.t("probeOther"));
    if (page === p) send(setProp(p.probeLine, "tone", answer.allowed ? "success" : "warning"), setText(p.probeOutcome, probeText(answer)));
  } catch (error) {
    if (page === p) send(setProp(p.probeLine, "tone", "danger"), setText(p.probeOutcome, s.t("probeFailed", { reason: reason(error) })));
  } finally {
    probing = false;
    // A page built during the call has its buttons disabled (`probing`): enable the ones shown, never the removed ones.
    if (page) send(...page.probeButtons.map((b) => setProp(b, "disabled", null)));
  }
}

/** Reads the rolls again, saying so on the page when it fails. */
async function refreshOrSay(): Promise<void> {
  try {
    await refresh();
  } catch (error) {
    if (page) send(setText(page.problem, s.t("readFailed", { reason: reason(error) })));
  }
}

// A roll happened, here or in a conversation: the history it carries is enough to redraw. Data
// of another shape is read again with a call.
onViewEvent(ROLLED, async (data) => {
  if (isHistory(data)) draw(data);
  else await refreshOrSay();
});

// The slot was resized, or the language changed: the same page laid out again, or built again
// in the new words with the rolls it showed.
onEnvironmentChange(({ size, locale }, changed) => {
  if (changed.includes("locale")) {
    s = strings(locale);
    send(...drawPage());
    if (last) draw(last);
  }
  send(...layout(size));
});

// The shell is ready: draw, then fill in from the backend. Rolls made before the tab opened are
// not replayed as notices: `history` gives them.
onInit(async (_context, init) => {
  s = strings(init.locale);
  compact = init.size === "compact";
  send(...drawPage());
  await refreshOrSay();
});

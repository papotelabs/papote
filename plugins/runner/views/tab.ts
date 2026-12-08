// The Runner tab (`shell.tab` `runner`, wiki: Runner plugin, The Runner tab), build steps 5 to 7:
// the scripts on the left, each with its state and ▶ or ■; the selected script on the right, its
// head (Start / Stop / Restart, Edit, Delete), **Needs your OK** with **Allow**, the form of **New
// script** and **Edit**, the empty states, in Run the live or last run's log (runLog.ts), with a
// failed run's banner and its last error lines, and in History its past runs with their stored
// logs (historyPane.ts). Marked `actsForPerson` in the manifest, so the core acts for the person
// while serving its calls. Bundled into dist/views/tab.js.
//
// The logs come from the backend's `run.log` events, which this view hands to the log shown (a
// view keeps its own place in each stored log, so several windows never show a line twice).
//
// The list is read from the backend's `scripts` at the start, on `scripts.changed` and
// `run.ended`, after each action, and again every 2 s while a run is live (30 s otherwise), through
// the SDK `poller` (paused while the tab is hidden, read again when it is shown). Each
// read redraws only what changed, and never the form or the log: the head and the log are two
// places, the log's kept while the same run is shown.

import {
  ROOT_ID, call, el, insert, navigate, onContext, onDispose, onEnvironmentChange, onInit, onViewEvent, poller, remove, send, setProp, virtualRows,
  type ElementNode, type VirtualRows,
} from "@papote/plugin/view";
import { body, deleteDialog, detail, loggedRun, type DetailActions, type DetailState, type Note, type ScriptView } from "./detail.ts";
import { ScriptForm, type Draft } from "./form.ts";
import { layoutOf, type Layout } from "./layout.ts";
import { message, reasonOf, why } from "./errors.ts";
import { HistoryPane } from "./historyPane.ts";
import { FEED, HISTORY_CHANGED, RETRY_MS, RUN_ENDED, asTail, type TailLine } from "./logModel.ts";
import { asListing, find, keyOf, pickOf, pollDelay, type Entry, type Listing, type Run } from "./model.ts";
import { Place } from "./place.ts";
import { rowKey, scriptRow } from "./rows.ts";
import { RunLog } from "./runLog.ts";
import { strings, type Key, type Strings } from "./strings.ts";

let w: Strings = strings("en");
let compact = false;
let query: Record<string, unknown> = {};
let listing: Listing | null = null;
let loadError: string | null = null;
/** The selected script's name, as the file writes it. */
let selected: string | null = null;
let form: { form: ScriptForm; id: number } | null = null;
let formCount = 0;
let scriptView: ScriptView = "run";
let note: { name: string; note: Note } | null = null;
/** Why the last action failed. */
let banner: string | null = null;
/** What the address named that is not there. */
let addressNote: string | null = null;
let deleting: Entry | null = null;
const busy = new Set<string>();

/** What is drawn now; the whole tree is built again when the layout changes. */
let layoutKey = "";
let list: { node: ElementNode<"ui-list">; rows: VirtualRows; sig: string; selected: string } | null = null;
let right: Place | null = null;
/** Under the head: the run's log, or what Run or History holds instead. */
let bodyPlace: Place | null = null;
let dialog: Place | null = null;
/** The log shown in `bodyPlace`, if any. */
let runLog: RunLog | null = null;
/** History, when `bodyPlace` shows it; the run whose log it opens. */
let historyPane: HistoryPane | null = null;
let historyChosen: string | null = null;
let logProblem: string | null = null;
/**
 * The last error lines of each failed run shown, by run id: asked once, or why they could not
 * be read (asked again [`RETRY_MS`] later, as the log is).
 */
const tails = new Map<string, TailLine[] | "asked" | { problem: string }>();

function current(): Entry | undefined {
  return listing && selected !== null ? find(listing, selected) : undefined;
}

// ---- reading -------------------------------------------------------------------------------

/** Reads `scripts` every `pollDelay` while shown; `load` reads at once and waits for the redraw. */
const poll = poller<Listing>({
  read: async () => {
    const got = asListing(await call<unknown>("scripts"));
    if (!got) throw new Error("the backend's answer was not a list of scripts");
    return got;
  },
  onAnswer: (got) => {
    listing = got;
    loadError = null;
    keepSelection();
    render();
  },
  onError: (e) => {
    loadError = message(e);
    render();
  },
  everyMs: () => pollDelay(listing),
  readOnStart: false,
});

function load(): Promise<void> {
  return poll.now();
}

/** Selects what the address names; a name or run that is not there says so. Never starts anything. */
function applyAddress(): void {
  if (!listing) return;
  const pick = pickOf(query, listing);
  addressNote = null;
  if (pick.kind === "script") {
    if (selected === null || keyOf(selected) !== keyOf(pick.name)) form = null;
    selected = pick.name;
    // A past run named by the address opens in History.
    const run = typeof query.run === "string" ? query.run : null;
    if (run !== null && find(listing, pick.name)?.run?.id !== run) {
      scriptView = "history";
      historyChosen = run;
    }
  } else if (pick.kind === "no-script") addressNote = w.t("address.noScript", { name: pick.name });
  else if (pick.kind === "no-run") addressNote = w.t("address.noRun", { id: pick.id });
  keepSelection();
}

/** A selection whose script is gone goes; at a regular width, the first script is shown. */
function keepSelection(): void {
  if (!listing) return;
  if (selected !== null && !find(listing, selected)) selected = null;
  if (selected === null && !compact) selected = listing.scripts.find((e) => e.name !== null)?.name ?? null;
}

// ---- actions ---------------------------------------------------------------------------------

/** Runs `work` for the script `name`, its buttons disabled meanwhile; a failure shows `failed`. */
async function act(name: string, failed: Key, work: () => Promise<void>): Promise<void> {
  busy.add(keyOf(name));
  banner = null;
  render();
  try {
    await work();
  } catch (e) {
    // The list is read again below, so what changed (a new version of the file, a script gone) shows.
    banner = w.t(failed, { name, reason: why(e, w) });
    // A script that needs its OK is shown with its Allow, not left in the list.
    if (reasonOf(e) === "needs-ok") select(name);
  } finally {
    busy.delete(keyOf(name));
  }
  await load();
}

function select(name: string | null): void {
  form = null;
  selected = name;
  scriptView = "run";
  historyChosen = null;
  addressNote = null;
  navigate({ query: name === null ? {} : { script: name } });
  render();
}

const actions: DetailActions = {
  start: (name) => void act(name, "failed.start", async () => { await call("start", { name }); }),
  stop: (run, name) => void act(name, "failed.stop", async () => { await call("stop", { run }); }),
  restart: (name) => void act(name, "failed.restart", async () => {
    await call("restart", { name });
    if (note && keyOf(note.name) === keyOf(name) && note.note.kind === "saved-running") note = null;
  }),
  allow: (script) => void act(script.name, "failed.allow", async () => {
    await call("allow", { name: script.name, digest: script.digest });
    note = { name: script.name, note: { kind: "allowed" } };
  }),
  edit: (e) => openForm(e),
  askDelete: (e) => {
    deleting = e;
    render();
  },
  cancelDelete: () => {
    deleting = null;
    render();
  },
  confirmDelete: (name) => {
    deleting = null;
    const version = listing?.version;
    void act(name, "failed.delete", async () => {
      await call("delete", version ? { name, version } : { name });
      select(null);
    });
  },
  view: (v) => {
    scriptView = v;
    render();
  },
  dismissNote: () => {
    note = null;
    render();
  },
  find: (query) => runLog?.find(query),
};

/** Reads the last error lines of the failed run `run` once; the banner shows them when they come. */
function askTail(run: Run): void {
  if (run.state !== "failed" || tails.has(run.id)) return;
  tails.set(run.id, "asked");
  void call<unknown>("tail", { run: run.id })
    .then((v) => tails.set(run.id, asTail(v) ?? []))
    .catch((e: unknown) => {
      tails.set(run.id, { problem: message(e) });
      // Forgotten after a while, so the next drawing of the run asks again.
      setTimeout(() => {
        if (!Array.isArray(tails.get(run.id))) tails.delete(run.id);
        render();
      }, RETRY_MS);
    })
    .then(() => render());
}

function setLogProblem(problem: string | null): void {
  if (problem === logProblem) return;
  logProblem = problem;
  render();
}

/** A form for `editing` (null: a new script), holding `start` when it replaces one already open. */
function makeForm(editing: Entry | null, start?: Draft): ScriptForm {
  return new ScriptForm(editing, listing?.path ?? "", w, {
    save: (args) => void save(args),
    cancel: () => {
      form = null;
      render();
    },
    askDelete: () => editing && actions.askDelete(editing),
  }, start);
}

function openForm(editing: Entry | null): void {
  banner = null;
  form = { form: makeForm(editing), id: ++formCount };
  render();
}

async function save(args: Record<string, unknown>): Promise<void> {
  const open = form;
  if (!open) return;
  const f = open.form;
  const version = listing?.version;
  f.setSaving(true);
  try {
    const answer = await call<{ script?: { name?: unknown }; running?: unknown }>("save", version ? { ...args, version } : args);
    const name = typeof answer?.script?.name === "string" ? answer.script.name : String(args.name);
    note = answer?.running === true ? { name, note: { kind: "saved-running" } } : null;
    // The list first, so the address that names the new script finds it.
    await load();
    if (form === open) select(name);
  } catch (e) {
    if (form === open) {
      f.setSaving(false);
      f.showError(w.t("failed.save", { reason: why(e, w) }));
    }
    await load();
  }
}

// ---- drawing ---------------------------------------------------------------------------------

function render(): void {
  const layout = layoutOf({ listing, loadError, compact, formOpen: form !== null, selected: selected !== null });
  // A whole-tab state is built again when what it says changes (another reason, another error).
  const key = JSON.stringify([layout.kind, layout.kind === "split" ? layout.panes : layout.text, w.locale]);
  if (key !== layoutKey) build(layout, key);
  updateList();
  updateRight();
  dialog?.set(deleting ? `delete:${deleting.name}` : "", () => (deleting && listing ? deleteDialog(deleting, listing.path, actions, w) : null));
}

/** Builds the tab's whole tree for `layout`. A form already drawn is made again with what it holds. */
function build(layout: Layout, key: string): void {
  const hadRoot = layoutKey !== "";
  layoutKey = key;
  list = null;
  right = null;
  bodyPlace = null;
  runLog?.dispose();
  runLog = null;
  historyPane?.dispose();
  historyPane = null;
  if (form) form = { form: makeForm(form.form.editing, form.form.values()), id: ++formCount };
  const dialogNode = el("ui-stack", { gap: 0 }, []);
  dialog = new Place(dialogNode);
  const body = layout.kind === "split" ? split(layout.panes) : layout.node(w, () => openForm(null), () => void load());
  // Both straight under the root: a `ui-scroll` or `ui-splitter` fills the tab only there.
  send(...(hadRoot ? [remove(ROOT_ID, 1), remove(ROOT_ID, 0)] : []), insert(ROOT_ID, 0, body), insert(ROOT_ID, 1, dialogNode));
}

function split(panes: "both" | "list" | "detail"): ElementNode {
  if (panes === "list") return leftPane();
  // The head in a row, which does not grow: only the stack below it takes the room left, where
  // the log fills it.
  const head = el("ui-row", {}, []);
  const under = el("ui-stack", { gap: 0 }, []);
  right = new Place(head);
  bodyPlace = new Place(under);
  const rightNode = el("ui-stack", { gap: 0 }, [head, under]);
  // A splitter's region scrolls by itself.
  if (panes === "both") return el("ui-splitter", { label: w.t("splitter"), value: 32, min: 20, max: 60 }, [leftPane(), rightNode]);
  // The script alone: the way back scrolls with it, so the scroll box is the tab's whole body.
  const back = el("ui-row", { padInline: 4, padBlock: 2 }, [el("ui-button", { size: "small", emphasis: "low", icon: "arrow-left" }, [w.t("back")], { press: () => select(null) })]);
  return el("ui-scroll", { label: w.t("title") }, [back, rightNode]);
}

function leftPane(): ElementNode {
  const rows = virtualRows({ insert, remove }, () => listing?.scripts.length ?? 0, (i) => {
    const e = listing?.scripts[i];
    return e ? scriptRow(e, i, w, Date.now(), e.name !== null && busy.has(keyOf(e.name)), actions) : null;
  }, { margin: 10 });
  const node = el("ui-list", { count: listing?.scripts.length ?? 0, label: w.t("scriptList"), density: "regular", typeahead: true }, [], {
    range: ({ from, to }) => send(...rows.range(from, to)),
    select: ({ key, via }) => {
      if (via === "click") pickRow(key);
    },
    activate: ({ key }) => pickRow(key),
  });
  rows.attach(node);
  list = { node, rows, sig: "", selected: "" };
  return el("ui-stack", { gap: 2, pad: 3 }, [
    el("ui-row", { justify: "between", align: "center", gap: 2 }, [
      el("ui-heading", { level: 2 }, [w.t("scripts")]),
      el("ui-button", { size: "small", icon: "plus" }, [w.t("newScript")], { press: () => openForm(null) }),
    ]),
    node,
    el("ui-text", { size: "small", emphasis: "low" }, [w.t("keptIn", { path: listing?.path ?? "" })]),
  ]);
}

function pickRow(key: string): void {
  const e = listing?.scripts.find((x, i) => rowKey(x, i) === key);
  if (e?.name) select(e.name);
}

function updateList(): void {
  if (!list || !listing) return;
  const l = listing;
  // What the rows show: they are drawn again only when it changes. A running time is a `ui-time`, kept by the shell; only today's date is here, for the times of day that name another day.
  const sig = JSON.stringify([new Date().toDateString(), [...busy], l.scripts]);
  const i = selected === null ? -1 : l.scripts.findIndex((e) => e.name !== null && keyOf(e.name) === keyOf(selected as string));
  const sel = i >= 0 ? rowKey(l.scripts[i] as Entry, i) : "";
  const records = [];
  if (sig !== list.sig) {
    list.sig = sig;
    records.push(setProp(list.node, "count", l.scripts.length), ...list.rows.refresh());
  }
  if (sel !== list.selected) {
    list.selected = sel;
    records.push(setProp(list.node, "selected", sel === "" ? [] : [sel]));
  }
  if (records.length > 0) send(...records);
}

/** A message over the right side, with a button that closes it. */
function messageBox(text: string, tone: "danger" | "warning", close: () => void): ElementNode {
  return el("ui-stack", { padInline: 4, padBlock: 2 }, [el("ui-callout", { tone, dismissible: true, dismissLabel: w.t("dismiss") }, [text], { dismiss: close })]);
}

function updateRight(): void {
  if (!right || !listing) return;
  const l = listing;
  if (form) {
    const open = form;
    right.set(`form:${open.id}`, () => open.form.node);
    showBody(null);
    return;
  }
  const e = current();
  const now = Date.now();
  const shownNote = note && e?.name && keyOf(note.name) === keyOf(e.name) ? note.note : null;
  const isBusy = e?.name ? busy.has(keyOf(e.name)) : false;
  const run = e ? loggedRun({ entry: e, view: scriptView }) : null;
  if (run) askTail(run);
  const tail = run ? tails.get(run.id) : undefined;
  const s: DetailState | null = e
    ? {
        entry: e, path: l.path, view: scriptView, busy: isBusy, note: shownNote, runsProblem: l.runsProblem,
        tail: Array.isArray(tail) ? tail : null, tailProblem: typeof tail === "object" && !Array.isArray(tail) ? tail.problem : null, logProblem,
      }
    : null;
  const sig = JSON.stringify([new Date(now).toDateString(), s, banner, addressNote, loadError]);
  right.set(sig, () => {
    const parts: ElementNode[] = [];
    if (banner) parts.push(messageBox(banner, "danger", () => { banner = null; render(); }));
    if (addressNote) parts.push(messageBox(addressNote, "warning", () => { addressNote = null; render(); }));
    if (loadError) parts.push(el("ui-stack", { padInline: 4, padBlock: 2 }, [el("ui-text", { size: "small", tone: "warning" }, [w.t("failed.reload", { reason: loadError })])]));
    if (s) parts.push(detail(s, actions, w, now));
    return el("ui-stack", { gap: 0 }, parts);
  });
  showBody(s);
}

/** Leaves what `bodyPlace` showed: its log or its History. */
function leaveBody(): void {
  runLog?.dispose();
  runLog = null;
  historyPane?.dispose();
  historyPane = null;
}

/** Under the head: the log of the run shown (kept while it is the same run), History, or what Run holds instead. */
function showBody(s: DetailState | null): void {
  if (!bodyPlace) return;
  const run = s ? loggedRun(s) : null;
  const e = s?.entry;
  if (s && run && e) {
    bodyPlace.set(`log:${run.id}`, () => {
      leaveBody();
      logProblem = null;
      runLog = new RunLog({ run: run.id, name: e.name ?? "", cwd: e.valid ? e.cwd : null, compact, past: false }, w, { problem: setLogProblem });
      return runLog.node;
    });
    return;
  }
  if (s?.view === "history" && e?.name) {
    const name = e.name;
    bodyPlace.set(`history:${keyOf(name)}`, () => {
      leaveBody();
      historyPane = new HistoryPane({ name, cwd: e.valid ? e.cwd : null, compact, chosen: historyChosen }, w, {
        toRun: () => actions.view("run"),
        opened: (id) => {
          historyChosen = id;
          navigate({ query: id === null ? { script: name } : { script: name, run: id } });
        },
      });
      void historyPane.load();
      return historyPane.node;
    });
    return;
  }
  leaveBody();
  bodyPlace.set(s ? JSON.stringify(["body", s.entry, s.view, s.busy]) : "", () => (s ? el("ui-stack", { pad: 4 }, [body(s, actions, w)]) : null));
}

// ---- the shell -------------------------------------------------------------------------------

function queryOf(context: unknown): Record<string, unknown> {
  const q = (context as { query?: unknown } | null)?.query;
  return typeof q === "object" && q !== null ? (q as Record<string, unknown>) : {};
}

onInit(async (context, init) => {
  w = strings(init.locale);
  compact = init.size === "compact";
  query = queryOf(context);
  render();
  poll.start();
  await load();
  applyAddress();
  render();
});

onContext((context) => {
  query = queryOf(context);
  applyAddress();
  render();
});

onEnvironmentChange((environment) => {
  w = strings(environment.locale);
  compact = environment.size === "compact";
  layoutKey = layoutKey === "" ? "" : "changed";
  render();
});

onViewEvent("scripts.changed", () => {
  void load();
});

// Lines reach the log while the tab is hidden too: the worker keeps its place in each log.
onViewEvent(FEED, (data) => {
  runLog?.feed(data);
  historyPane?.feed(data);
});

onViewEvent(RUN_ENDED, (data) => {
  runLog?.ended(data);
  historyPane?.ended(data);
  void load();
});

onViewEvent(HISTORY_CHANGED, () => {
  void historyPane?.load();
});

onDispose(() => {
  poll.stop();
  leaveBody();
});

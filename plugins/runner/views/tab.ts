// The Runner tab (`shell.tab` `runner`, wiki: Runner plugin, The Runner tab), build steps 5 to 7:
// the scripts on the left (scriptList.ts), each with its state and ▶ or ■; the selected script on
// the right, its head (Start / Stop / Restart, Edit, Delete), **Needs your OK** with **Allow**, the
// form of **New script** and **Edit**, the empty states, in Run the live or last run's log
// (runLog.ts), with a failed run's last error lines, and in History its past runs
// with their stored logs (historyPane.ts). Marked `actsForPerson` in the manifest, so the core
// acts for the person while serving its calls. Bundled into dist/views/tab.js.
//
// Several scripts can be selected: the right side then says how many, with Start, Restart, Stop
// and Delete for all of them (summary.ts). A right-click on a row opens the view's own menu
// (menu.ts), for that script or for the selection it is in. An action runs through acting.ts, which
// tells what it failed for in a toast, never in the layout.
//
// The logs come from the backend's `run.log` events, which this view hands to the log shown (a
// view keeps its own place in each stored log, so several windows never show a line twice).
//
// The list is read from the backend's `scripts` at the start, on `scripts.changed` and
// `run.ended`, after each action, and again on a timer (reading.ts, which tells a failed read in a
// toast). Each read redraws only what changed, and never the form or the log: the head and the log
// are two places, the log's kept while the same run is shown.

import {
  ROOT_ID, el, call, insert, keptState, navigate, onContext, onDispose, onEnvironmentChange, onInit, onViewEvent, remove, send,
  type ElementNode, type SelectPayload,
} from "@papote/plugin/view";
import { actor } from "./acting.ts";
import { callout, deleteDialog, detail, loggedRun, type DetailActions, type DetailState, type Note, type ScriptView } from "./detail.ts";
import { FormHost } from "./formHost.ts";
import { keptRows } from "./kept.ts";
import { TOAST } from "./failures.ts";
import { isNoFolder, layoutOf, type Layout } from "./layout.ts";
import { why } from "./errors.ts";
import { FEED, HISTORY_CHANGED, RUN_ENDED } from "./logModel.ts";
import { scriptMenu, type BulkActions, type MenuActions } from "./menu.ts";
import { find, keyOf, pickOf, queryOf, scriptAddress, type Entry, type Listing } from "./model.ts";
import { Place } from "@papote/plugin-common/place";
import { scriptsReader } from "./reading.ts";
import { nameKey } from "./rows.ts";
import { RunPane } from "./runPane.ts";
import type { ListHooks, ScriptList } from "./scriptList.ts";
import { afterSelect, entriesOf, keysOf, planOf, sameKeys, targetsOf, type Named } from "./selection.ts";
import { strings, type Strings } from "./strings.ts";
import { summary } from "./summary.ts";
import { scriptColumn, splitTree, type Column } from "./tabTree.ts";

let w: Strings = strings("en");
let compact = false;
let query: Record<string, unknown> = {};
let listing: Listing | null = null;
let loadError: string | null = null;
/** The selected script's name, as the file writes it: the one the right side shows. */
let selected: string | null = null;
/** The rows selected in the list, by key: the selected script's, or several (selection.ts). */
let marked: string[] = [];
let scriptView: ScriptView = "run";
let note: { name: string; note: Note } | null = null;
/** What the address named that is not there. */
let addressNote: string | null = null;
/** The address and the kept form were applied to a list read. */
let addressed = false;
/** The scripts Delete asks about. */
let deleting: Entry[] | null = null;
/** The right-click menu open: the rows it acts on (none: the list's own menu) and where. */
let menu: { keys: string[]; at: { x: number; y: number }; id: number } | null = null;
let menuCount = 0;
const busy = new Set<string>();
const isBusy = (name: string): boolean => busy.has(keyOf(name));

/** What is drawn now; the whole tree is built again when the layout changes. */
let layoutKey = "";
let scripts: ScriptList | null = null;
/** Side by side, the right column: the form, or the selected script's column. */
let side: Place | null = null;
let right: Place | null = null;
/** Above the tab: Delete's confirmation, or the menu. */
let dialog: Place | null = null;

function current(): Entry | undefined {
  return listing && selected !== null ? find(listing, selected) : undefined;
}

// ---- reading -------------------------------------------------------------------------------

const reader = scriptsReader(TOAST.scripts, {
  words: () => w,
  listing: () => listing,
  untold: isNoFolder,
  done: (got, error) => {
    if (got) {
      listing = got;
      keepSelection();
      // The first list read: what the address names, and the form left open, before it is drawn.
      if (!addressed) {
        addressed = true;
        applyAddress();
        forms.restore();
      }
    }
    loadError = error;
    render();
  },
});

/** Reads the list at once and waits for the redraw. */
const load = (): Promise<void> => reader.load();

/** Selects what the address names; a name or run that is not there says so. Never starts anything. */
function applyAddress(): void {
  if (!listing) return;
  const pick = pickOf(query, listing);
  addressNote = null;
  if (pick.kind === "script") {
    if (forms.open && (selected === null || keyOf(selected) !== keyOf(pick.name))) forms.close();
    selected = pick.name;
    // A selection of several that holds the script stays; any other gives way to it.
    if (!marked.includes(nameKey(pick.name))) marked = [nameKey(pick.name)];
    // History when the address says so, or names a past run (opened there); else Run.
    const run = typeof query.run === "string" && query.run !== "" ? query.run : null;
    const past = run !== null && find(listing, pick.name)?.run?.id !== run;
    scriptView = past || query.view === "history" ? "history" : "run";
    if (scriptView === "history") pane.chosen = past ? run : null;
  } else if (pick.kind === "no-script") addressNote = w.t("address.noScript", { name: pick.name });
  else if (pick.kind === "no-run") addressNote = w.t("address.noRun");
  keepSelection();
}

/** A selection whose script is gone goes; at a regular width, the first script is shown. */
function keepSelection(): void {
  if (!listing) return;
  const rows = keysOf(listing);
  marked = marked.filter((k) => rows.includes(k));
  if (selected !== null && !find(listing, selected)) selected = null;
  if (selected !== null || compact) return;
  selected = listing.scripts.find((e) => e.name !== null)?.name ?? null;
  if (selected !== null && marked.length === 0) marked = [nameKey(selected)];
}

// ---- actions ---------------------------------------------------------------------------------

/** Runs an action on scripts, one after the other (acting.ts); what failed is a toast. */
const act = actor({ words: () => w, busy, keyOf, render: () => render(), load, needsOk: (name) => select(name) });

function select(name: string | null): void {
  forms.close();
  selected = name;
  marked = name === null ? [] : [nameKey(name)];
  scriptView = "run";
  pane.chosen = null;
  addressNote = null;
  navigate({ query: name === null ? {} : { script: name } });
  render();
}

/** The list's selection changed: a click that leaves one row selected shows its script. */
function onSelect(p: SelectPayload): void {
  if (!listing) return;
  marked = afterSelect(p, keysOf(listing));
  const only = marked.length === 1 ? entriesOf(listing, marked)[0] : undefined;
  // At the compact size the script takes the list's place, so only a plain click opens it there.
  if (p.via === "click" && only?.name && !(compact && (p.mods.ctrl || p.mods.shift))) select(only.name);
  else render();
}

function askDelete(entries: Entry[]): void {
  if (entries.length === 0) return;
  deleting = entries;
  render();
}

const startOne = async ({ name }: { name: string }): Promise<void> => { await call("start", { name }); };
const stopOne = async ({ run }: { run: string }): Promise<void> => { await call("stop", { run }); };
const restartOne = async ({ name }: { name: string }): Promise<void> => {
  await call("restart", { name });
  if (note && keyOf(note.name) === keyOf(name) && note.note.kind === "saved-running") note = null;
};

/** The person's OK of a script as the list showed it: the backend refuses a digest that is no longer the file's. */
const allowOne = async ({ name, digest }: { name: string; digest: string }): Promise<void> => { await call("allow", { name, digest }); };

const actions: DetailActions = {
  start: (name) => void act([{ name }], "start", startOne),
  stop: (run, name) => void act([{ name, run }], "stop", stopOne),
  restart: (name) => void act([{ name }], "restart", restartOne),
  allow: (script) => void act([script], "allow", async () => {
    await allowOne(script);
    note = { name: script.name, note: { kind: "allowed" } };
  }),
  edit: (e) => openForm(e),
  askDelete: (e) => askDelete([e]),
  cancelDelete: () => {
    deleting = null;
    render();
  },
  confirmDelete: () => {
    const gone = (deleting ?? []).filter((e): e is Named => e.name !== null);
    deleting = null;
    let version = listing?.version;
    let left = false;
    void act(gone, "delete", async ({ name }) => {
      const answer = await call<{ version?: unknown } | null>("delete", version ? { name, version } : { name });
      // The file's new version, which the next script of several is deleted from.
      if (typeof answer?.version === "string") version = answer.version;
      if (!left) select(null);
      left = true;
    });
  },
  view: (v) => {
    scriptView = v;
    if (selected !== null) navigate({ query: scriptAddress(selected, v, v === "history" ? pane.chosen : null) });
    render();
  },
  dismissNote: () => {
    note = null;
    render();
  },
  find: (query) => pane.find(query),
  openRun: (id) => {
    scriptView = "history";
    pane.openRun(id);
    if (selected !== null) navigate({ query: scriptAddress(selected, "history", id) });
    render();
  },
};

/** Under the head: the run's log, or what Run or History holds instead. */
const pane = new RunPane({ words: () => w, compact: () => compact, actions, redraw: render });

/** What acts on several scripts: the selection's buttons and the menu's entries. */
const bulk: BulkActions = {
  start: (entries) => void act(entries, "start", startOne),
  stop: (entries) => void act(entries.map((e) => ({ name: e.name, run: e.run.id })), "stop", stopOne),
  restart: (entries) => void act(entries, "restart", restartOne),
  allow: (entries) => void act(entries, "allow", allowOne),
  remove: (entries) => askDelete(entries),
};

const menuActions: MenuActions = {
  ...bulk,
  open: (name) => select(name),
  edit: (e) => {
    select(e.name);
    openForm(e);
  },
  newScript: () => openForm(null),
  close: () => {
    menu = null;
    render();
  },
};

/** What a menu or a key acts on becomes the selection, so the rows drawn selected are the ones acted on. */
function targets(key: string | undefined, via: "mouse" | "key"): string[] {
  const keys = targetsOf(marked, key, via);
  if (keys.length > 0) marked = keys;
  return keys;
}

const listHooks: ListHooks = {
  listing: () => listing,
  busy: (key) => busy.has(key),
  rows: actions,
  newScript: () => openForm(null),
  select: onSelect,
  activate: (key) => {
    const name = listing ? entriesOf(listing, [key])[0]?.name : null;
    if (name) select(name);
  },
  menu: (key, at, via) => {
    menu = { keys: targets(key, via), at, id: ++menuCount };
    render();
  },
  selectAll: () => {
    if (listing) marked = keysOf(listing);
    render();
  },
  remove: (key) => {
    const keys = targets(key, "key");
    if (listing) askDelete(planOf(entriesOf(listing, keys), isBusy).remove);
    render();
  },
};

/** The form open, kept with what is typed (formHost.ts). */
const forms = new FormHost({
  words: () => w,
  compact: () => compact,
  listing: () => listing,
  selected: () => selected,
  save: (args) => void save(args),
  askDelete: (e) => actions.askDelete(e),
  back: () => select(null),
  redraw: () => render(),
});
const openForm = (editing: Entry | null): void => forms.openFor(editing);

async function save(args: Record<string, unknown>): Promise<void> {
  const open = forms.open;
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
    if (forms.open === open) select(name);
  } catch (e) {
    if (forms.open === open) {
      f.setSaving(false);
      f.showError(w.t("failed.save", { reason: why(e, w) }));
    }
    await load();
  }
}

// ---- drawing ---------------------------------------------------------------------------------

/** What tells a layout from another: a whole-tab state by what it says, the form alone by which form it is. */
function sigOf(layout: Layout): string {
  const what = layout.kind === "split" ? [layout.panes, layout.panes === "form" ? forms.open?.id : 0] : layout.text;
  return JSON.stringify([layout.kind, what, w.locale]);
}

function render(): void {
  // Several scripts selected are shown as the list's selection, never as one script.
  const layout = layoutOf({ listing, loadError, compact, formOpen: forms.open !== null, selected: selected !== null && marked.length < 2 });
  if (sigOf(layout) !== layoutKey) build(layout);
  scripts?.update(busy, marked);
  // Several rows selected are kept (one alone is the address's); those of scripts gone are dropped first.
  const rows = marked.length > 1 ? marked : [];
  if (!sameKeys(rows, keptRows.get())) keptRows.set(rows);
  updateRight();
  const [l, gone, open] = [listing, deleting, menu];
  if (l && gone) dialog?.set(`delete:${gone.map((e) => e.name).join("\n")}`, () => deleteDialog(gone, l.path, actions, w));
  else if (l && open) dialog?.set(`menu:${open.id}`, () => scriptMenu(entriesOf(l, open.keys), open.at, isBusy, menuActions, w));
  else dialog?.set("", () => null);
}

/** Builds the tab's whole tree for `layout`. A form already drawn is made again with what it holds. */
function build(layout: Layout): void {
  const hadRoot = layoutKey !== "";
  scripts = null;
  side = null;
  right = null;
  pane.attach(null);
  forms.remake();
  layoutKey = sigOf(layout);
  const dialogNode = el("ui-stack", { gap: 0 }, []);
  dialog = new Place(dialogNode);
  const body = layout.kind === "split" ? split(layout.panes) : layout.node(w, () => openForm(null), () => void reader.load(true));
  // Both straight under the root: a `ui-scroll`, a column that holds one, or a `ui-splitter` fills the tab only there.
  send(...(hadRoot ? [remove(ROOT_ID, 1), remove(ROOT_ID, 0)] : []), insert(ROOT_ID, 0, body), insert(ROOT_ID, 1, dialogNode));
}

/** The script's column takes its places: the head's, and the log's under it. */
function useColumn(column: Column): ElementNode {
  right = column.head;
  pane.attach(column.under);
  return column.node;
}

function split(panes: "both" | "list" | "detail" | "form"): ElementNode {
  const tree = splitTree(panes, w, listHooks, forms.open?.form.node ?? null, () => select(null));
  scripts = tree.scripts;
  side = tree.side;
  if (tree.column) useColumn(tree.column);
  return tree.body;
}

/** What the right side says above the script or the selection: an address that names what is not there. */
function notes(): ElementNode[] {
  if (!addressNote) return [];
  return [el("ui-stack", { padInline: 4, padBlock: 2 }, [callout(addressNote, () => { addressNote = null; render(); }, w)])];
}

function updateRight(): void {
  if (!listing) return;
  const l = listing;
  // Side by side, the right column is the form or the script's column, built when one takes the other's place.
  const open = forms.open;
  side?.set(open ? `form:${open.id}` : "script", () => {
    right = null;
    pane.attach(null);
    return open ? open.form.node : useColumn(scriptColumn());
  });
  if (!right) return;
  const now = Date.now();
  const said = [new Date(now).toDateString(), addressNote];
  const several = marked.length > 1 ? entriesOf(l, marked) : [];
  if (several.length > 1) {
    right.set(JSON.stringify(["many", several, [...busy], said]), () => summary(several, isBusy, bulk, w, now, notes()));
    pane.show(null);
    return;
  }
  const e = current();
  const shownNote = note && e?.name && keyOf(note.name) === keyOf(e.name) ? note.note : null;
  const run = e ? loggedRun({ entry: e, view: scriptView }) : null;
  const s: DetailState | null = e
    ? { entry: e, path: l.path, view: scriptView, busy: e.name ? isBusy(e.name) : false, note: shownNote, runsProblem: l.runsProblem, ...pane.tailOf(run), logProblem: pane.logProblem }
    : null;
  right.set(JSON.stringify([s, said]), () => (s ? detail(s, actions, w, now, notes()) : el("ui-stack", { gap: 0 }, notes())));
  pane.show(s);
}

// ---- the shell -------------------------------------------------------------------------------

onInit(async (context, init) => {
  w = strings(init.locale);
  compact = init.size === "compact";
  query = queryOf(context);
  // A new size sends `init` again: only the first takes what the person left (the rows selected,
  // the form open), read before anything is drawn; the first list read applies the address.
  const again = addressed;
  await keptState().load();
  if (!again) marked = keptRows.get();
  render();
  reader.start();
  await load();
  if (again) applyAddress();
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
onViewEvent(FEED, (data) => pane.feed(data));

onViewEvent(RUN_ENDED, (data) => {
  pane.ended(data);
  void load();
});

onViewEvent(HISTORY_CHANGED, () => pane.reloadHistory());

onDispose(() => {
  reader.stop();
  pane.leave();
});

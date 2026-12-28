// The Runner tab (`shell.tab` `runner`, wiki: Runner plugin, The Runner tab), build steps 5 to 7:
// the scripts on the left (scriptList.ts), each with its state and ▶ or ■; the selected script on
// the right, its head (Start / Stop / Restart, Edit, Delete), **Needs your OK** with **Allow**, the
// form of **New script** and **Edit**, the empty states, in Run the live or last run's log
// (runLog.ts), with a failed run's banner and its last error lines, and in History its past runs
// with their stored logs (historyPane.ts). Marked `actsForPerson` in the manifest, so the core
// acts for the person while serving its calls. Bundled into dist/views/tab.js.
//
// Several scripts can be selected: the right side then says how many, with Start, Restart, Stop
// and Delete for all of them (summary.ts). A right-click on a row opens the view's own menu
// (menu.ts), for that script or for the selection it is in.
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
  ROOT_ID, call, el, insert, navigate, onContext, onDispose, onEnvironmentChange, onInit, onViewEvent, poller, remove, send,
  type ElementNode, type SelectPayload,
} from "@papote/plugin/view";
import { deleteDialog, detail, loggedRun, type DetailActions, type DetailState, type Note, type ScriptView } from "./detail.ts";
import { ScriptForm, type Draft } from "./form.ts";
import { layoutOf, type Layout } from "./layout.ts";
import { message, reasonOf, why } from "./errors.ts";
import { FEED, HISTORY_CHANGED, RUN_ENDED } from "./logModel.ts";
import { scriptMenu, type BulkActions, type MenuActions } from "./menu.ts";
import { asListing, find, keyOf, pickOf, pollDelay, type Entry, type Listing } from "./model.ts";
import { Place } from "@papote/plugin-common/place";
import { nameKey } from "./rows.ts";
import { RunPane } from "./runPane.ts";
import { ScriptList, type ListHooks } from "./scriptList.ts";
import { afterSelect, entriesOf, keysOf, planOf, targetsOf, type Named } from "./selection.ts";
import { strings, type Key, type Strings } from "./strings.ts";
import { summary } from "./summary.ts";

let w: Strings = strings("en");
let compact = false;
let query: Record<string, unknown> = {};
let listing: Listing | null = null;
let loadError: string | null = null;
/** The selected script's name, as the file writes it: the one the right side shows. */
let selected: string | null = null;
/** The rows selected in the list, by key: the selected script's, or several (selection.ts). */
let marked: string[] = [];
let form: { form: ScriptForm; id: number } | null = null;
let formCount = 0;
let scriptView: ScriptView = "run";
let note: { name: string; note: Note } | null = null;
/** Why the last action failed, a line a script. */
let banner: string | null = null;
/** What the address named that is not there. */
let addressNote: string | null = null;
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
let right: Place | null = null;
/** Above the tab: Delete's confirmation, or the menu. */
let dialog: Place | null = null;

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
    // A selection of several that holds the script stays; any other gives way to it.
    if (!marked.includes(nameKey(pick.name))) marked = [nameKey(pick.name)];
    // A past run named by the address opens in History.
    const run = typeof query.run === "string" ? query.run : null;
    if (run !== null && find(listing, pick.name)?.run?.id !== run) {
      scriptView = "history";
      pane.chosen = run;
    }
  } else if (pick.kind === "no-script") addressNote = w.t("address.noScript", { name: pick.name });
  else if (pick.kind === "no-run") addressNote = w.t("address.noRun", { id: pick.id });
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

/** A refusal that is the file's, not the script's: the next script would meet it too. */
const FILE_REASONS: ReadonlySet<string | null> = new Set(["changed", "unreadable"]);

/**
 * Runs `work` for each script of `items`, one after the other, their buttons disabled meanwhile;
 * a failure shows `failed` with the script's name.
 */
async function act<T extends { name: string }>(items: readonly T[], failed: Key, work: (item: T) => Promise<void>): Promise<void> {
  for (const { name } of items) busy.add(keyOf(name));
  banner = null;
  render();
  const problems: string[] = [];
  for (const item of items) {
    try {
      await work(item);
    } catch (e) {
      // The list is read again below, so what changed (a new version of the file, a script gone) shows.
      problems.push(w.t(failed, { name: item.name, reason: why(e, w) }));
      banner = problems.join("\n");
      // A script that needs its OK is shown with its Allow, not left in the list.
      if (items.length === 1 && reasonOf(e) === "needs-ok") select(item.name);
      if (FILE_REASONS.has(reasonOf(e))) break;
    }
  }
  for (const { name } of items) busy.delete(keyOf(name));
  await load();
}

function select(name: string | null): void {
  form = null;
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
  start: (name) => void act([{ name }], "failed.start", startOne),
  stop: (run, name) => void act([{ name, run }], "failed.stop", stopOne),
  restart: (name) => void act([{ name }], "failed.restart", restartOne),
  allow: (script) => void act([script], "failed.allow", async () => {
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
    void act(gone, "failed.delete", async ({ name }) => {
      const answer = await call<{ version?: unknown } | null>("delete", version ? { name, version } : { name });
      // The file's new version, which the next script of several is deleted from.
      if (typeof answer?.version === "string") version = answer.version;
      if (!left) select(null);
      left = true;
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
  find: (query) => pane.find(query),
  openRun: (id) => {
    scriptView = "history";
    pane.openRun(id);
    if (selected !== null) navigate({ query: { script: selected, run: id } });
    render();
  },
};

/** Under the head: the run's log, or what Run or History holds instead. */
const pane = new RunPane({ words: () => w, compact: () => compact, actions, redraw: render });

/** What acts on several scripts: the selection's buttons and the menu's entries. */
const bulk: BulkActions = {
  start: (entries) => void act(entries, "failed.start", startOne),
  stop: (entries) => void act(entries.map((e) => ({ name: e.name, run: e.run.id })), "failed.stop", stopOne),
  restart: (entries) => void act(entries, "failed.restart", restartOne),
  allow: (entries) => void act(entries, "failed.allow", allowOne),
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
  // Several scripts selected are shown as the list's selection, never as one script.
  const layout = layoutOf({ listing, loadError, compact, formOpen: form !== null, selected: selected !== null && marked.length < 2 });
  // A whole-tab state is built again when what it says changes (another reason, another error).
  const key = JSON.stringify([layout.kind, layout.kind === "split" ? layout.panes : layout.text, w.locale]);
  if (key !== layoutKey) build(layout, key);
  scripts?.update(busy, marked);
  updateRight();
  // The list alone (the compact size) has no right side to say why an action failed: it says it.
  const lone = right ? null : banner;
  scripts?.note.set(lone ?? "", () => (lone ? callout(lone, "danger", () => { banner = null; render(); }) : null));
  const [l, gone, open] = [listing, deleting, menu];
  if (l && gone) dialog?.set(`delete:${gone.map((e) => e.name).join("\n")}`, () => deleteDialog(gone, l.path, actions, w));
  else if (l && open) dialog?.set(`menu:${open.id}`, () => scriptMenu(entriesOf(l, open.keys), open.at, isBusy, menuActions, w));
  else dialog?.set("", () => null);
}

/** Builds the tab's whole tree for `layout`. A form already drawn is made again with what it holds. */
function build(layout: Layout, key: string): void {
  const hadRoot = layoutKey !== "";
  layoutKey = key;
  scripts = null;
  right = null;
  pane.attach(null);
  if (form) form = { form: makeForm(form.form.editing, form.form.values()), id: ++formCount };
  const dialogNode = el("ui-stack", { gap: 0 }, []);
  dialog = new Place(dialogNode);
  const body = layout.kind === "split" ? split(layout.panes) : layout.node(w, () => openForm(null), () => void load());
  // Both straight under the root: a `ui-scroll` or `ui-splitter` fills the tab only there.
  send(...(hadRoot ? [remove(ROOT_ID, 1), remove(ROOT_ID, 0)] : []), insert(ROOT_ID, 0, body), insert(ROOT_ID, 1, dialogNode));
}

function leftPane(): ElementNode {
  scripts = new ScriptList(listHooks, w);
  return scripts.node;
}

function split(panes: "both" | "list" | "detail"): ElementNode {
  if (panes === "list") return leftPane();
  // The head in a row, which does not grow: only the stack below it takes the room left, where
  // the log fills it.
  const head = el("ui-row", {}, []);
  const under = el("ui-stack", { gap: 0 }, []);
  right = new Place(head);
  pane.attach(new Place(under));
  const rightNode = el("ui-stack", { gap: 0 }, [head, under]);
  // A splitter's region scrolls by itself.
  if (panes === "both") return el("ui-splitter", { label: w.t("splitter"), value: 32, min: 20, max: 60 }, [leftPane(), rightNode]);
  // The script alone: the way back scrolls with it, so the scroll box is the tab's whole body.
  const back = el("ui-row", { padInline: 4, padBlock: 2 }, [el("ui-button", { size: "small", emphasis: "low", icon: "arrow-left" }, [w.t("back")], { press: () => select(null) })]);
  return el("ui-scroll", { label: w.t("title") }, [back, rightNode]);
}

/** A message with a button that closes it, a line of `text` a line of its own. */
function callout(text: string, tone: "danger" | "warning", close: () => void): ElementNode {
  const lines = text.split("\n");
  const said = lines.length === 1 ? [text] : [el("ui-stack", { gap: 1 }, lines.map((line) => el("ui-text", {}, [line])))];
  return el("ui-callout", { tone, dismissible: true, dismissLabel: w.t("dismiss") }, said, { dismiss: close });
}

/** What the right side says above the script or the selection: a failed action, a bad address, a failed read. */
function notes(): ElementNode[] {
  const boxed = (node: ElementNode) => el("ui-stack", { padInline: 4, padBlock: 2 }, [node]);
  const parts: ElementNode[] = [];
  if (banner) parts.push(boxed(callout(banner, "danger", () => { banner = null; render(); })));
  if (addressNote) parts.push(boxed(callout(addressNote, "warning", () => { addressNote = null; render(); })));
  if (loadError) parts.push(boxed(el("ui-text", { size: "small", tone: "warning" }, [w.t("failed.reload", { reason: loadError })])));
  return parts;
}

function updateRight(): void {
  if (!right || !listing) return;
  const l = listing;
  if (form) {
    const open = form;
    right.set(`form:${open.id}`, () => open.form.node);
    pane.show(null);
    return;
  }
  const now = Date.now();
  const said = [new Date(now).toDateString(), banner, addressNote, loadError];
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
onViewEvent(FEED, (data) => pane.feed(data));

onViewEvent(RUN_ENDED, (data) => {
  pane.ended(data);
  void load();
});

onViewEvent(HISTORY_CHANGED, () => pane.reloadHistory());

onDispose(() => {
  poll.stop();
  pane.leave();
});

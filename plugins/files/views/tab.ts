// The Files tab (wiki: Files plugin › The tab): on the left the Explorer (explorer.ts) or the
// Search side (searchSide.ts), on the right the open files' tabs (openFiles.ts) over the current
// file in the editor (filePane.ts); Ctrl P's picker (quickOpen.ts) and the dialogs (dialogs.ts)
// over them.
//
// The current file is the tab's address: `/w/<ws>/files/src/main.rs` (decision 25), so a link,
// Back, a `file:` link or a Ctrl K result opens it, in a tab of its own (or the one it has).
// Picking a tab navigates as opening a file does. A reload keeps the file in the address, and
// the other tabs come back from the view's store (openFiles.ts). One-off hints in the query (address.ts): `line`
// rings lines, `find` opens the editor's find bar, `search` runs the Search side, `view` shows a
// Markdown file as Text or Rendered (markdown.ts; its links come back as `followLink`); each is
// dropped with a `replace` once used. `sent` in the query, with no file, is a text a reply was sent
// (sent.ts): a read-only tab of its own, whose address keeps it. The row menu's items, and the commands (Ctrl P, Ctrl ⇧ F,
// New file, New folder) run while the tab is shown, reach the view as the backend's `action`
// notice; a command run from another tab comes as the hint `do`. In a `compact` slot the
// sides stack; under 40rem they take turns (turns.ts): opening a file shows its page. With `wt` in the address the tab shows that worktree (root.ts): a banner says so,
// and each root keeps its own tabs and buffers. Bundled into dist/views/tab.js by `pnpm build`.

import { ROOT_ID, command, el, insert, keptState, navigate, onContext, onEnvironmentChange, onInit, onViewEvent, send, setProp, toast, unsavedDocuments, type MutationRecord, type ViewSize } from "@papote/plugin/view";
import { isAction, isFileInfo, isFolderInfo, type Action } from "../shared/types.ts";
import { hasHint, moved, placeOf, readAddress, segmentsOf, within, type Address } from "./address.ts";
import { PathDialog, SaveDialog } from "./dialogs.ts";
import { EditsRun } from "./editsApply.ts";
import { readEdits } from "./editsModel.ts";
import { Explorer } from "./explorer.ts";
import { FilePane, type Hints } from "./filePane.ts";
import { isMarkdown } from "./markdown.ts";
import type { Mode } from "./mode.ts";
import { OpenFiles } from "./openFiles.ts";
import { PlaceHistory } from "./placeHistory.ts";
import { QuickOpen, SYMBOL_PREFIX, type Pick } from "./quickOpen.ts";
import { call, docPlace, noticePath, onGone, rootKey, setWorktree, worktree } from "./root.ts";
import { savedText } from "./savedText.ts";
import { SearchSide } from "./searchSide.ts";
import { isSent, noteSent } from "./sent.ts";
import { SideTabs, type Side } from "./sideTabs.ts";
import { strings, type Strings } from "./strings.ts";
import { Trash } from "./trash.ts";
import { Turns } from "./turns.ts";
import { reason } from "./util.ts";
import { ViewMemory } from "./viewState.ts";
import { RootSwitch } from "./rootSwitch.ts";
import * as kept from "./kept.ts";
import { restoreKept } from "./restoreKept.ts";
import { WorktreeBanner } from "./worktreeBanner.ts";

let s: Strings = strings("en");
const words = () => s;

const pathDialog = new PathDialog(s.t("cancel"), kept.pathDrafts);
const saveDialog = new SaveDialog(() => ({
  title: (name) => s.t("closeTitle", { name }),
  body: s.t("closeBody"),
  save: s.t("closeSave"),
  discard: s.t("closeDiscard"),
  cancel: s.t("cancel"),
}));

const views = new ViewMemory(kept.places);
/** The places visited, for Alt Left and Alt Right; kept with the root they were walked in. */
const history = new PlaceHistory(() => {
  const trail = history.kept(rootKey());
  if (trail === null) kept.trail.clear();
  else kept.trail.set(trail);
});

const pane = new FilePane({
  strings: words,
  views,
  modes: kept.modes,
  marksChanged: () => {
    explorer.draw();
    explorer.refreshDecorations();
    open.marks();
  },
  folder: (path) => {
    open.notAFile(path);
    void explorer.reveal(path, true);
  },
  link: (path, anchor) => void followLink(path, anchor),
  navigate: (path, line) => visit(path, line),
  references: (found) => {
    if (searchSide.showReferences(found)) showSide("search");
  },
  cursor: (path, line, col) => history.cursor(path, line, col),
  history: (direction) => { void step(direction); },
  close: (path) => void open.close([path]),
  gone: (path) => searchSide.gone(path),
  edits: (found) => {
    const event = readEdits(found);
    if (event !== null) void editsRun.handle(event).catch((error: unknown) => { console.error("files: edits:", error); });
  },
});

/** A rename's or code action's edits to the other files (editsApply.ts). */
const editsRun = new EditsRun({
  strings: words,
  editorOf: (path) => pane.editorOf(path),
  dirty: (path) => pane.dirty.has(path),
  baseOf: (path) => pane.sync.watch.knownVersion(path),
  read: (path) => savedText(path),
  applyEdits: (edits, versions) => call<unknown>("editor.applyEdits", versions === undefined ? { edits } : { edits, versions }),
  apply: (editor, base, changes, label) => { command(editor, "apply", { base, changes, label }); },
});

const open = new OpenFiles({ strings: words, pane, dialog: saveDialog, views, show: (path, replace) => showTab(path, replace) });

/** Shows `path` (null: none) as the current tab, the address following (`replace`: no new entry). */
async function showTab(path: string | null, replace: boolean): Promise<void> {
  navigate({ ...placeOf(path), replace });
  await display(path);
}

/** Shows `path` (null: none) in the pane and as the current tab; the tree reveals a file newly shown. */
async function display(path: string | null, hints: Hints = {}): Promise<void> {
  // A root being left goes first (rootSwitch.ts): what is asked meanwhile is shown at the new root.
  for (let swap = roots.swapped(); swap; swap = roots.swapped()) await swap;
  open.shown(path);
  if (path === null) {
    // No file shown (the last tab closed): the list shows, in a narrow window.
    send(...turns.toList());
    if (pane.current() !== null) await pane.show(null);
    explorer.shownChanged();
    return;
  }
  const known = pane.current() === path;
  if (!known) history.visit(path);
  await pane.show(path, hints);
  explorer.shownChanged();
  if (pane.current() !== path) return;
  // A text a reply was sent (sent.ts) is no file of the tree.
  if (!known && !isSent(path)) await explorer.reveal(path);
}

/** The file shown, for what acts on a file of the root: none while a text sent is shown. */
function fileShown(): string | null {
  const path = pane.current();
  return path !== null && isSent(path) ? null : path;
}

/** Opens `path` (at `line`, or in `view`): into the address, a push, which the tab then follows (`follow`); the page shows (turns.ts). */
function openFile(path: string, line?: number, view?: Mode): void {
  send(...turns.toPage());
  const query: Record<string, string> = {};
  if (line !== undefined) query.line = String(line);
  if (view !== undefined) query.view = view;
  navigate({ path: segmentsOf(path), query });
}

// --- Back and Forward through the places visited (placeHistory.ts) -----------------------------------

/**
 * A jump to `path` at `line` (a definition, a reference, a symbol, a search result, a Ctrl P pick):
 * the place left stays in the history as it was, the place going to follows it, and the file opens there.
 */
function visit(path: string, line?: number, col?: number): void {
  history.jump({ path, line: line ?? 1, col: col ?? 0 });
  openFile(path, line);
}

/** Alt Left or Alt Right: to the place before or after this one, in its file, the cursor put back there. */
async function step(direction: "back" | "forward"): Promise<void> {
  const place = history.move(direction);
  if (place === null) return;
  send(...turns.toPage());
  if (place.path !== pane.current()) await showTab(place.path, false);
  pane.revealAt(place.line, place.col);
}

/**
 * A link followed in a rendered document: a file opens (another Markdown file with an anchor
 * Rendered; the anchor is not scrolled to yet: the address carries no anchor hint), a folder is revealed
 * in the tree, a path that cannot be opened is said in a toast. The document itself: nothing.
 */
async function followLink(path: string, anchor?: string): Promise<void> {
  if (path === pane.current()) return;
  let info: unknown;
  try {
    info = await call<unknown>("file.info", { path });
  } catch (error) {
    toast(s.t("linkFailed", { path, reason: reason(error) }), { id: "files-link", tone: "warning" });
    return;
  }
  if (isFolderInfo(info)) {
    showSide("explorer");
    await explorer.reveal(path, true);
  } else if (isFileInfo(info)) {
    openFile(info.path, undefined, anchor !== undefined && isMarkdown(info.path) ? "rendered" : undefined);
  }
}

const explorer = new Explorer({
  strings: words,
  dialog: pathDialog,
  trees: kept.trees,
  dirty: () => pane.dirty,
  shown: fileShown,
  open: (path) => openFile(path),
  renamed: (from, to) => {
    pane.marks.renamed(from, to);
    open.renamed(from, to);
    history.renamed((p) => (within(p, from) ? moved(p, from, to) : null));
    searchSide.gone(from);
    const now = pane.current();
    if (now === null || !within(now, from)) return;
    // The address follows the file shown, renamed from the list: the list stays in its turn.
    quiet.add(moved(now, from, to));
    navigate({ path: segmentsOf(moved(now, from, to)), query: {}, replace: true });
  },
  renamedAt: (key, from, to) => {
    pane.marks.renamedAt(key, from, to);
    open.renamedAt(key, from, to);
    views.renamedAt(key, from, to);
  },
  delete: (path) => void trashEntry(path),
});

const trash = new Trash({ strings: words, open, explorer, dirty: (path) => pane.dirty.has(path), showExplorer: () => showSide("explorer"), gone: (path) => searchSide.gone(path) });
const trashEntry = (path: string): Promise<void> => trash.trashEntry(path);

onViewEvent("trashed", (data) => trash.notice(data));

const searchSide = new SearchSide(words, (path, line) => visit(path, line), kept.search);
const quickOpen = new QuickOpen(words, (pick: Pick) => visit(pick.path, pick.line, pick.col));
/** The left side: the tabs and the side shown, kept. */
const sides = new SideTabs(words, { explorer, search: searchSide }, (side) => { kept.side.set(side); });
/** The list side and the file page taking turns while narrow (turns.ts); the button back names the side. */
const turns = new Turns(() => s.t("backToPane", { pane: s.t(sides.current) }));
/** Addresses this tab set for the file shown, renamed from the list: following them keeps the list's turn. */
const quiet = new Set<string>();
/** Shows `side` (`focus`: its search field), and the list in a narrow window. */
const showSide = (side: Side, focus = false): void => {
  sides.show(side, focus);
  send(...turns.toList());
};

// --- The root: the workspace folder, or the worktree the address names (`wt`, root.ts) ------------

const banner = new WorktreeBanner();
const roots = new RootSwitch({
  strings: words, pane, views, open, explorer, searchSide, history, quickOpen, pathDialog,
  banner: (slug) => send(...banner.records(slug, s)),
  showTab,
});

onGone((slug) => void roots.giveUp(slug));

// --- The address and the actions ------------------------------------------------------------------

/** The address changed (a link, Back, a palette result): show what it names, apply its hints. */
async function follow(context: Record<string, unknown>): Promise<void> {
  const a: Address = readAddress(context);
  // A hint on the tab's root (a command run from another tab, a search with no file named) keeps
  // the file the tab has open: the hint's address is replaced by that file's.
  // A text a reply was sent (sent.ts) is the document shown, and its part of the query stays.
  const sent = a.sent ? noteSent(a.sent) : null;
  const shown = sent ?? (a.path === "" ? null : a.path);
  const keep = shown === null && hasHint(a) ? pane.current() : null;
  if (hasHint(a)) navigate({ ...(keep !== null || sent !== null ? placeOf(keep ?? sent) : { query: {} }), replace: true });
  if (a.search !== undefined) {
    showSide("search", true);
    void searchSide.search(a.search);
  }
  if (a.command !== undefined) act({ action: a.command });
  if (keep !== null) return;
  const hints = { ...(a.line ? { line: a.line } : {}), ...(a.find !== undefined ? { find: a.find } : {}), ...(a.view ? { view: a.view } : {}) };
  // An address that names another file, or a place in this one (a `file:` link, Back), shows the
  // page; this tab's own (the file it shows, renamed from the list) does not.
  const elsewhere = shown !== null && (shown !== pane.current() || hints.line !== undefined || hints.find !== undefined);
  if (shown !== null && !quiet.delete(shown) && elsewhere) send(...turns.toPage());
  await display(shown, hints);
}

/** A menu item or command, relayed by the backend. */
function act(a: Action): void {
  switch (a.action) {
    case "open":
      if (a.path) openFile(a.path);
      return;
    case "new-file":
    case "new-folder":
      showSide("explorer");
      explorer.create(a.action === "new-folder", a.path ?? fileShown());
      return;
    case "copy":
      if (a.path) explorer.copy(a.path);
      return;
    case "paste":
      if (a.path !== undefined) void explorer.paste(a.path);
      return;
    case "rename":
      if (a.path) explorer.rename(a.path);
      return;
    case "delete":
      if (a.path) void trashEntry(a.path);
      return;
    case "quick-open":
      quickOpen.open();
      return;
    case "search-files":
      showSide("search", true);
      return;
    case "go-to-symbol":
      quickOpen.open(SYMBOL_PREFIX);
      return;
    case "go-back":
      void step("back");
      return;
    case "go-forward":
      void step("forward");
      return;
    case "format-document":
      pane.editorCommand("format.run", {});
      return;
    case "rename-symbol":
      pane.editorCommand("rename.run", {});
      return;
    case "quick-fix":
      pane.editorCommand("actions.run", { only: "quickfix" });
      return;
  }
  if (a.path) tabAction(a.action, a.path);
}

/** An item of an editor tab's menu, on the tab of `path`. */
function tabAction(action: Action["action"], path: string): void {
  switch (action) {
    case "tab-close":
      void open.close([path]);
      return;
    case "tab-close-others":
      void open.close(open.tabs.others(path), path);
      return;
    case "tab-close-right":
      void open.close(open.tabs.rightOf(path), path);
      return;
    case "tab-save":
      void open.save(path);
      return;
    case "tab-reveal":
      showSide("explorer");
      void explorer.reveal(path, true);
      return;
  }
}

/** The keys of the file side: Ctrl W closes the current tab, Ctrl Tab and Ctrl Shift Tab go to the next and previous. */
const FILE_KEYS = ["Mod+W", "Ctrl+Tab", "Ctrl+Shift+Tab"];

function fileKey(name: string): void {
  const now = open.tabs.current;
  if (name === "Mod+W" && now !== null) void open.close([now]);
  else if (name === "Ctrl+Tab") void open.cycle(1);
  else if (name === "Ctrl+Shift+Tab") void open.cycle(-1);
}

/**
 * The keys of the whole tab: Alt Left and Alt Right go back and forward through the places visited
 * (the editor sends its own as the `history` event, since its keymap takes them first), Ctrl T opens
 * the symbols of the workspace.
 */
const PAGE_KEYS = ["Alt+ArrowLeft", "Alt+ArrowRight", "Mod+T"];

function pageKey(name: string): void {
  if (name === "Alt+ArrowLeft") void step("back");
  else if (name === "Alt+ArrowRight") void step("forward");
  else if (name === "Mod+T") quickOpen.open(SYMBOL_PREFIX);
}

onViewEvent("action", (data) => {
  if (isAction(data)) act(data);
});

// Files wrote a file for the agent: the editor showing it looks at the disk now.
onViewEvent("disk", (data) => {
  const path = noticePath(data);
  if (path !== null) pane.sync.diskNotice(path);
});

// An agent's edit of a file with unsaved edits was held (decision 13): show it in the editor.
onViewEvent("proposal", (data) => {
  const path = noticePath(data);
  if (path !== null) pane.sync.proposalNotice(path);
});

/**
 * Asks the backend for the editor's options once, before any file is shown. Until they come the
 * widget's defaults hold and nothing is saved by itself (autoSave.ts): a person who turned auto
 * save off never gets a save made on the default. After a failure they come with the next
 * `options` notice, or when the tab is opened again.
 */
async function loadOptions(): Promise<void> {
  try {
    pane.setOptions(await call<unknown>("editor.options", {}));
  } catch (error) {
    console.warn("files: no editor options from the backend; the defaults apply, without auto save", error);
  }
}

// Files' settings for the editor changed (the live text, auto save): the pane takes them.
onViewEvent("options", (data) => pane.setOptions(data));

// A plugin filling the editor's slots was added or removed: the editor asks them all again.
onViewEvent("contributors", () => pane.extensions.refresh());

// --- The page ---------------------------------------------------------------------------------------

// The tabs run flush to the side's top, left and right edges; each side pads its own top block.
const left = el("ui-stack", { gap: 0 }, [banner.node, sides.tabs, sides.box]);
// The tabs run across the file side only, over the file's head row.
// Above them, while narrow and the page's turn (turns.ts), the button back to the list.
const right = el("ui-stack", { keys: FILE_KEYS }, [turns.back.node, open.strip.node, pane.node], { key: ({ name }) => fileKey(name) });
// `keep`: the share the person dragged comes back; 30 is where it starts.
const split = el("ui-splitter", { label: s.t("splitLabel"), value: 30, min: 15, max: 70, keep: "split", narrow: turns.current }, [left, right], {
  narrow: ({ narrow }) => send(...turns.setNarrow(narrow)),
});
turns.attach(split);
let compact = false;

/** The splitter for the size class: side by side, or stacked when `compact`. */
function layout(size: ViewSize): MutationRecord[] {
  const next = size === "compact";
  if (next === compact) return [];
  compact = next;
  return [setProp(split, "direction", compact ? "column" : "row")];
}

/** The words of the page (its own, then each part's). */
function relabel(): void {
  send(setProp(split, "label", s.t("splitLabel")), ...sides.relabelRecords(), ...turns.relabel());
  pathDialog.relabel(s.t("cancel"));
  explorer.relabel();
  searchSide.relabel();
  quickOpen.relabel();
  pane.relabel();
  open.strip.relabel();
  send(...banner.records(worktree(), s));
}

onEnvironmentChange((env, changed) => {
  send(...layout(env.size));
  if (changed.includes("locale")) {
    s = strings(env.locale);
    relabel();
  }
  if (changed.includes("worktree")) void roots.show(env.worktree);
});

/**
 * The newest address the view was given: the init's, then each `onContext`'s. The start awaits a
 * while, and an address that comes meanwhile is the one its last `follow` shows, not the init's.
 */
let latest: Record<string, unknown> = {};

// The promise goes back to the SDK, so a throw in `follow` fails the view instead of escaping it.
onContext((context) => {
  latest = context;
  return follow(context);
});

onInit(async (context, init) => {
  latest = context;
  s = strings(init.locale);
  setWorktree(typeof init.worktree === "string" ? init.worktree : null);
  const page = el("ui-stack", { gap: 2, keys: PAGE_KEYS }, [split, pathDialog.node, saveDialog.node, quickOpen.node], { key: ({ name }) => pageKey(name) });
  send(insert(ROOT_ID, 0, page), ...layout(init.size));
  relabel();
  // The remembered Wrap lines choice, read once the header it redraws is in the shell and beside the
  // options, so the first editor is made with both. It never rejects: a failed read leaves wrapping off.
  const wrap = pane.extensions.restoreWrap();
  // What the view kept (kept.ts), and the files the shell holds with unsaved edits (kept over a
  // restart too): both read before the side, the tree, the tabs and the first file are drawn, so
  // the Unsaved marks, Close asking and a rename refused hold from the first frame. Neither rejects
  // but with the view gone.
  const [, unsaved] = await Promise.all([keptState().load(), unsavedDocuments()]);
  pane.marks.seedDirty(rootKey(), unsaved.flatMap((d) => { const at = docPlace(d.doc); return at === null ? [] : [{ ...at, cold: !d.loaded }]; }));
  restoreKept({ searchSide, sides, history, pane, explorer });
  await loadOptions();
  await wrap;
  await pane.show(null);
  const first = worktree();
  await explorer.options.restore();
  await explorer.load();
  // A gone worktree falls back (giveUp), without its address.
  if (worktree() !== first || roots.giving !== null) return;
  // The tabs of before the reload come back (openFiles.ts); the address still says which file is shown.
  const last = await open.restore();
  // `pane.show(null)` above may have cleared a file an address of meanwhile opened: show the newest.
  await follow(latest);
  if (last !== null && pane.current() === null && open.tabs.has(last)) {
    send(...turns.toPage());
    await showTab(last, true);
  }
});

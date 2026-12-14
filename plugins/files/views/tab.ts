// The Files tab (wiki: Files plugin › The tab): on the left the Explorer (explorer.ts), the
// Search side (searchSide.ts) or the References side (referencesSide.ts), on the right the open files' tabs (openFiles.ts) over the current
// file in the editor (filePane.ts); Ctrl P's picker (quickOpen.ts) and the dialogs (dialogs.ts)
// over them.
//
// The current file is the tab's address: `/w/<ws>/files/src/main.rs` (decision 25), so a link,
// Back, a `file:` link or a Ctrl K result opens it, in a tab of its own (or the one it has).
// Picking a tab navigates as opening a file does. The other tabs live as long as the view: a
// reload keeps only the file in the address. One-off hints in the query (address.ts): `line`
// rings lines, `find` opens the editor's find bar, `search` runs the Search side, `view` shows a
// Markdown file as Text or Rendered (markdown.ts; its links come back as `followLink`); each is
// dropped with a `replace` once used. The row menu's items, and the commands (Ctrl P, Ctrl ⇧ F,
// New file, New folder) run while the tab is shown, reach the view as the backend's `action`
// notice; a command run from another tab comes as the hint `do`. In a `compact` slot the
// sides stack. With `wt` in the address the tab shows that worktree (root.ts): a banner says so,
// and each root keeps its own tabs and buffers. Bundled into dist/views/tab.js by `pnpm build`.

import { ROOT_ID, el, insert, navigate, onContext, onEnvironmentChange, onInit, onViewEvent, remove, send, setProp, toast, type MutationRecord, type ViewSize } from "@papote/plugin/view";
import { isAction, isFileInfo, isFolderInfo, type Action } from "../shared/types.ts";
import { hasHint, moved, nameOf, readAddress, segmentsOf, within, type Address } from "./address.ts";
import { PathDialog, SaveDialog } from "./dialogs.ts";
import { Explorer } from "./explorer.ts";
import { FilePane, type Hints } from "./filePane.ts";
import { isMarkdown } from "./markdown.ts";
import type { Mode } from "./mode.ts";
import { OpenFiles } from "./openFiles.ts";
import { QuickOpen, type Pick } from "./quickOpen.ts";
import { ReferencesSide } from "./referencesSide.ts";
import { call, noticePath, onGone, rootKey, setWorktree, worktree } from "./root.ts";
import { SearchSide } from "./searchSide.ts";
import { strings, type Strings } from "./strings.ts";
import { reason } from "./util.ts";
import { ViewMemory } from "./viewState.ts";
import { WorktreeBanner } from "./worktreeBanner.ts";

let s: Strings = strings("en");
const words = () => s;

const pathDialog = new PathDialog(s.t("cancel"));
const saveDialog = new SaveDialog(() => ({
  title: (name) => s.t("closeTitle", { name }),
  body: s.t("closeBody"),
  save: s.t("closeSave"),
  discard: s.t("closeDiscard"),
  cancel: s.t("cancel"),
}));

const views = new ViewMemory();

const pane = new FilePane({
  strings: words,
  views,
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
  navigate: (path, line) => openFile(path, line),
  references: (found) => {
    if (referencesSide.show(found)) showSide("references");
  },
});

const open = new OpenFiles({ strings: words, pane, dialog: saveDialog, views, show: (path, replace) => showTab(path, replace) });

/** Shows `path` (null: none) as the current tab, the address following (`replace`: no new entry). */
async function showTab(path: string | null, replace: boolean): Promise<void> {
  navigate({ path: path === null ? [] : segmentsOf(path), query: {}, replace });
  await display(path);
}

/** Shows `path` (null: none) in the pane and as the current tab; the tree reveals a file newly shown. */
async function display(path: string | null, hints: Hints = {}): Promise<void> {
  open.shown(path);
  if (path === null) {
    if (pane.current() !== null) await pane.show(null);
    return;
  }
  const known = pane.current() === path;
  await pane.show(path, hints);
  if (pane.current() !== path) return;
  if (!known) await explorer.reveal(path);
}

/** Opens `path` (at `line`, or in `view`): into the address, a push, which the tab then follows (`follow`). */
function openFile(path: string, line?: number, view?: Mode): void {
  const query: Record<string, string> = {};
  if (line !== undefined) query.line = String(line);
  if (view !== undefined) query.view = view;
  navigate({ path: segmentsOf(path), query });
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
  dirty: () => pane.dirty,
  open: (path) => openFile(path),
  renamed: (from, to) => {
    pane.renamed(from, to);
    open.renamed(from, to);
    const now = pane.current();
    if (now !== null && within(now, from)) navigate({ path: segmentsOf(moved(now, from, to)), query: {}, replace: true });
  },
  delete: (path) => void trashEntry(path),
});

// --- Delete, to the system trash, with Undo (decisions 8 and 28) ----------------------------------

/** What `file.trash` answers: `token` undoes it, null when the host kept no copy (too large). */
const isTrashed = (v: unknown): v is { path: string; token: string | null } =>
  typeof v === "object" && v !== null && typeof (v as { path?: unknown }).path === "string" && ((v as { token?: unknown }).token === null || typeof (v as { token?: unknown }).token === "string");

/**
 * Sends `path`, a file or a folder, to the system trash. Its open files close first, asking about
 * unsaved edits as closing a tab does; Cancel there deletes nothing. A toast offers Undo while
 * the host keeps its copy. The host never deletes for good: a drive with no trash is said.
 */
async function trashEntry(path: string): Promise<void> {
  const name = nameOf(path);
  const inside = open.tabs.paths.filter((p) => within(p, path));
  if (inside.length > 0) {
    await open.close(inside);
    if (inside.some((p) => open.tabs.has(p))) return;
  }
  let done: unknown;
  try {
    done = await call<unknown>("file.trash", { path });
    if (!isTrashed(done)) throw new Error("the backend answered something else");
  } catch (error) {
    toast(s.t("trashFailed", { name, reason: reason(error) }), { id: "files-trash", tone: "danger" });
    return;
  }
  await trashed(done.path, done.token);
}

/** `path` went to the trash (from this tab, or the agent's delete): the tree and the toast. */
async function trashed(path: string, token: string | null): Promise<void> {
  const name = nameOf(path);
  await explorer.removed(path);
  if (token === null) toast(s.t("trashedNoUndo", { name }), { id: "files-trash" });
  else toast(s.t("trashed", { name }), { id: "files-trash", action: { label: s.t("undo"), run: () => void restoreEntry(token, name) } });
}

// The agent's delete sent a file to the trash (it is refused for a file with unsaved edits): its
// tab closes without asking, and the toast offers the same Undo.
onViewEvent("trashed", (data) => {
  const path = noticePath(data);
  const token = (data as { token?: unknown } | null)?.token;
  if (path === null) return;
  void (async () => {
    const inside = open.tabs.paths.filter((p) => within(p, path) && !pane.dirty.has(p));
    if (inside.length > 0) await open.close(inside);
    await trashed(path, typeof token === "string" ? token : null);
  })();
});

/** Undo of a delete: the host puts the item back from its copy, never over an entry. */
async function restoreEntry(token: string, name: string): Promise<void> {
  try {
    const back = await call<unknown>("file.restore", { token });
    const path = (back as { path?: unknown } | null)?.path;
    if (typeof path !== "string") throw new Error("the backend answered something else");
    showSide("explorer");
    await explorer.restored(path);
    toast(s.t("restored", { name }), { id: "files-trash", timeoutMs: 3000 });
  } catch (error) {
    toast(s.t("restoreFailed", { name, reason: reason(error) }), { id: "files-trash", tone: "danger" });
  }
}

const searchSide = new SearchSide(words, (path, line) => openFile(path, line));
const referencesSide = new ReferencesSide(words, (path, line) => openFile(path, line));
const quickOpen = new QuickOpen(words, (pick: Pick) => openFile(pick.path, pick.line));

// --- The root: the workspace folder, or the worktree the address names (`wt`, root.ts) ------------

const banner = new WorktreeBanner();
/** Root changes run one after another: each leaves the pane and swaps the state of the one before. */
let switching: Promise<void> = Promise.resolve();
/** The worktree being given up because it is gone: its calls' failures say nothing more. */
let giving: string | null = null;

function showRoot(next: string | null, keepFile = true): Promise<void> {
  switching = switching.then(() => switchRoot(next, keepFile)).catch((error: unknown) => { console.warn(`files: showing another root failed: ${reason(error)}`); });
  return switching;
}

/**
 * The tab shows the root `next` (a slug, null for the main checkout). Tabs and buffers belong to
 * their root: the strip, the unsaved buffers, the editors' places and the tree's open folders of
 * each are kept, and nothing is asked or moved. The file shown stays when the new root has it
 * (`keepFile`), else the root's last current tab shows, else none; the address follows with a
 * `replace`, its hints dropped. The search on screen runs again; Paste forgets its item.
 */
async function switchRoot(next: string | null, keepFile: boolean): Promise<void> {
  if (next === worktree()) return;
  const [from, to] = [rootKey(), rootKey(next)];
  const was = pane.current();
  await pane.show(null);
  pane.showRoot(from, to);
  views.showRoot(from, to);
  open.showRoot(from, to);
  setWorktree(next);
  send(...banner.records(next, s));
  void searchSide.rerun();
  await explorer.showRoot(from, to);
  // Gone, or another root asked for meanwhile; a file the address opened meanwhile stays.
  const overtaken = () => worktree() !== next || (next !== null && giving === next) || pane.current() !== null;
  if (overtaken()) return;
  const stays = keepFile && was !== null && (await isFile(was));
  if (overtaken()) return;
  await showTab(stays ? was : open.tabs.current, true);
}

/** Whether `path` is a file of the root shown. */
async function isFile(path: string): Promise<boolean> {
  try {
    return isFileInfo(await call<unknown>("file.info", { path }));
  } catch {
    return false;
  }
}

/**
 * A call answered that the worktree shown is gone (ended, discarded, its folder deleted): the
 * address goes back to the main checkout, which the tab shows, never opening its file of the same
 * path. The worktree's tabs with unsaved edits stay in memory, unshown; the others are dropped.
 */
async function giveUp(slug: string): Promise<void> {
  if (giving === slug || worktree() !== slug) return;
  giving = slug;
  // The path goes too: the main checkout's file of the same path is another file.
  navigate({ path: [], query: {}, worktree: null, replace: true });
  await showRoot(null, false);
  const key = rootKey(slug);
  const unsaved = open.dropClean(key, pane.dirtyAt(key));
  explorer.forgetRoot(key);
  giving = null;
  const words = unsaved === 0 ? s.t("worktreeGone", { slug }) : s.plural("worktreeGoneUnsaved", unsaved, { slug });
  toast(words, { id: "files-worktree", tone: "warning" });
}

onGone((slug) => void giveUp(slug));

// --- The left side: Explorer or Search ------------------------------------------------------------

type Side = "explorer" | "search" | "references";

/** The side a tab key names; an unknown key is the explorer. */
function sideKey(key: string): Side {
  return key === "search" || key === "references" ? key : "explorer";
}
let side: Side = "explorer";
const explorerTab = el("ui-tab", { key: "explorer", label: s.t("explorer"), icon: "folder", current: true });
const searchTab = el("ui-tab", { key: "search", label: s.t("search"), icon: "search", current: false });
const referencesTab = el("ui-tab", { key: "references", label: s.t("references"), icon: "list-tree", current: false });
const sideTabs = el("ui-tabs", { label: s.t("sideLabel") }, [explorerTab, searchTab, referencesTab], {
  select: ({ key }) => showSide(sideKey(key)),
});
const sideBox = el("ui-stack", { gap: 1 }, [explorer.mount()]);

/**
 * The two tabs' words and which is current, set on the same nodes: a tab taken out and put back
 * would lose the keyboard focus the person had on it.
 */
function tabProps(): MutationRecord[] {
  return [
    setProp(explorerTab, "label", s.t("explorer")),
    setProp(explorerTab, "current", side === "explorer"),
    setProp(searchTab, "label", s.t("search")),
    setProp(searchTab, "current", side === "search"),
    setProp(referencesTab, "label", s.t("references")),
    setProp(referencesTab, "current", side === "references"),
  ];
}

function sideOf(which: Side): Explorer | SearchSide | ReferencesSide {
  if (which === "search") return searchSide;
  return which === "references" ? referencesSide : explorer;
}

/**
 * Shows one side in place of the one shown. The side taken out stops sending records (the shell no
 * longer holds its nodes); the side shown builds a new node from what it kept, as a removed node
 * cannot be inserted again.
 */
function showSide(next: Side): void {
  if (next === side) return;
  const previous = side;
  side = next;
  const gone = sideOf(previous);
  const shown = sideOf(next);
  const out = remove(sideBox, 0);
  gone.unmount();
  send(out, insert(sideBox, 0, shown.mount()), ...tabProps());
}

// --- The address and the actions ------------------------------------------------------------------

/** The address changed (a link, Back, a palette result): show what it names, apply its hints. */
async function follow(context: Record<string, unknown>): Promise<void> {
  const a: Address = readAddress(context);
  // A hint on the tab's root (a command run from another tab, a search with no file named) keeps
  // the file the tab has open: the hint's address is replaced by that file's.
  const keep = a.path === "" && hasHint(a) ? pane.current() : null;
  if (hasHint(a)) navigate({ ...(keep !== null ? { path: segmentsOf(keep) } : {}), query: {}, replace: true });
  if (a.search !== undefined) {
    showSide("search");
    void searchSide.search(a.search);
  }
  if (a.command !== undefined) act({ action: a.command });
  if (keep !== null) return;
  const hints = { ...(a.line ? { line: a.line } : {}), ...(a.find !== undefined ? { find: a.find } : {}), ...(a.view ? { view: a.view } : {}) };
  await display(a.path === "" ? null : a.path, hints);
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
      explorer.create(a.action === "new-folder", a.path ?? pane.current());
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
      showSide("search");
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

/** Asks the backend for the editor's options once; the defaults hold until they come. */
async function loadOptions(): Promise<void> {
  try {
    pane.setOptions(await call<unknown>("editor.options", {}));
  } catch (error) {
    console.warn("files: no editor options from the backend; the defaults apply", error);
  }
}

// Files' settings for the editor changed (the live text, auto save): the pane takes them.
onViewEvent("options", (data) => pane.setOptions(data));

// A plugin filling the editor's slots was added or removed: the editor asks them all again.
onViewEvent("contributors", () => pane.extensions.refresh());

// --- The page ---------------------------------------------------------------------------------------

// The tabs run flush to the side's top, left and right edges; each side pads its own top block.
const left = el("ui-stack", {}, [banner.node, sideTabs, sideBox]);
// The tabs run across the file side only, over the file's head row.
const right = el("ui-stack", { keys: FILE_KEYS }, [open.strip.node, pane.node], { key: ({ name }) => fileKey(name) });
const split = el("ui-splitter", { label: s.t("splitLabel"), value: 30, min: 15, max: 70 }, [left, right]);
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
  send(setProp(split, "label", s.t("splitLabel")), setProp(sideTabs, "label", s.t("sideLabel")), ...tabProps());
  pathDialog.relabel(s.t("cancel"));
  explorer.relabel();
  searchSide.relabel();
  referencesSide.relabel();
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
  if (changed.includes("worktree")) void showRoot(env.worktree);
});

// The promise goes back to the SDK, so a throw in `follow` fails the view instead of escaping it.
onContext((context) => follow(context));

onInit(async (context, init) => {
  s = strings(init.locale);
  setWorktree(typeof init.worktree === "string" ? init.worktree : null);
  const page = el("ui-stack", { gap: 2 }, [split, pathDialog.node, saveDialog.node, quickOpen.node]);
  send(insert(ROOT_ID, 0, page), ...layout(init.size));
  relabel();
  await loadOptions();
  await pane.show(null);
  const first = worktree();
  await explorer.load();
  // A gone worktree falls back (giveUp), without its address.
  if (worktree() !== first || giving !== null) return;
  await follow(context);
});

// The open file against the disk and the agent (wiki: Files plugin, decisions 2, 3 and 13;
// Code editor widget › As built: stage E3), for the file pane (filePane.ts):
//
// - **Changes on disk.** diskWatch.ts notices them and this sends the editor `rebase`. The editor
//   merges what does not touch the unsaved lines and says `merged`: a strip ("Merged from disk"),
//   with **Undo the merge** (`merge.undo`) and **Compare**, and a toast with **Compare** (a toast
//   has one action, decision 31). A clash says `conflict`: a strip with **Compare**, **Keep mine**
//   (`conflict.keepMine`) and **Take theirs** (`conflict.takeTheirs`), and a toast; `resolved`
//   then gives the strip's note.
// - **`onDiskChange: ask`** (Files' setting, in the options): the backend's `editor.changes` answers
//   `reload` for every change, so the editor never merges and says `conflict` for any change to a
//   dirty buffer; the strip and the toast then say so without claiming a clash of lines.
// - **Compare** is a `ui-diff` above the editor, "On disk" (read through `editor.open` and
//   `.read`) against "Yours" (the editor's document) in `resolve` mode; it closes with its Close
//   button, when no change is left (`hunks` 0), or on `resolved`. The editor stays: the diff edits
//   the same document, and the editor is what tells the pane `dirty` and `saved`.
// - **Proposals** (decision 13). The pane tells the backend each dirty flip (`editor.dirty`); an
//   agent's edit of a dirty file is held there and listed by `editor.proposals`, asked when the
//   editor is `ready` and when the backend's notice `proposal` names the file shown; each is sent
//   as `proposal.show`. The editor's `proposal` event goes back as `editor.proposal`. A stale one
//   gets a strip with **Compare**: a read-only diff of the agent's text (`proposal.open`) against
//   the buffer.
// - **Deleted on disk.** A look that finds the file gone (deleted or moved), or a save refused
//   `gone`, gives a strip: the editor keeps the text and its Unsaved mark; **Save again** writes
//   the file back as the editor's base (`editor.recreate`), then the editor's own save writes the
//   edits (the pane's save does both; auto save waits meanwhile); **Discard** drops the edits and
//   closes the tab. The file coming back on disk takes the strip away.

import { command, el, onVisibilityChange, remove, setProp, setText, text, toast, visible, watchPaths, type ElementNode, type MutationRecord, type Region, type WireText } from "@papote/plugin/view";
import type { CodeEditorEvents, TextChange } from "@papote/plugin";
import { nameOf } from "./address.ts";
import { atRoot, call, docId, watchPath } from "./root.ts";
import { DiskWatch } from "./diskWatch.ts";
import { EDGE } from "./inset.ts";
import { isSent } from "./sent.ts";
import type { Strings } from "./strings.ts";
import { reason } from "./util.ts";

/** The strip under the file's head. */
export type Note =
  | { kind: "none" }
  | { kind: "merged"; count: number; lines: number[] }
  | { kind: "unmerged" }
  | { kind: "conflict" }
  | { kind: "resolved"; choice: "mine" | "theirs" }
  | { kind: "stale"; id: string }
  /** The file is no longer on disk (deleted or moved): Save writes it back (`recreate`). */
  | { kind: "deleted" };

/** What the diff above the editor compares the buffer with. */
type Compare = { kind: "disk" } | { kind: "proposal"; id: string };

/** Lines named in the merged strip at most. */
const LINES_NAMED = 5;

/** What the pane gives. */
export interface SyncHooks {
  strings(): Strings;
  /** The file shown and its editor (null while none is drawn). */
  current(): string | null;
  editor(): ElementNode<"ui-code-editor"> | null;
  /** The strip or the compare changed: draw them again. */
  redraw(): void;
  /** `path` changed on disk (after the editor's `rebase`, if one is shown): an image preview follows it. */
  changed?(path: string): void;
  /** Whether `path` has unsaved edits: the deleted strip's words and buttons follow. */
  unsaved?(path: string): boolean;
  /** The deleted strip's Save again on unsaved edits: the pane's save of `path`, which writes the file back first (`recreate`). */
  save?(path: string): void;
  /** The deleted strip's Discard: the edits of `path` are dropped and its tab closes. */
  discard?(path: string): void;
}

/** A proposal as `editor.proposals` lists it; anything else is dropped. */
function proposalsOf(answer: unknown): { id: string; base: string; changes: TextChange[] }[] {
  const list = (answer as { proposals?: unknown } | null)?.proposals;
  if (!Array.isArray(list)) return [];
  return list.filter(
    (p): p is { id: string; base: string; changes: TextChange[] } =>
      typeof p === "object" && p !== null && typeof p.id === "string" && typeof p.base === "string" && Array.isArray(p.changes),
  );
}

type Timers = { schedule: (fn: () => void, ms: number) => unknown; cancel: (handle: unknown) => void };

const realTimers: Timers = {
  schedule: (fn, ms) => setTimeout(fn, ms),
  cancel: (handle) => clearTimeout(handle as number),
};

/** Names this view's Papote watches apart (one at a time is kept; the server ends the others). */
let watchCount = 0;

const quiet = (p: Promise<unknown>) => void p.catch((e: unknown) => console.error("files:", e));

export class DiskSync {
  private note: Note = { kind: "none" };
  /** `onDiskChange` is `ask`: every change to a dirty buffer asks, overlapping or not. */
  private askAlways = false;
  private compare: Compare | null = null;
  /** The merged strip as last drawn, while it may be on screen. */
  private strip: { row: ElementNode<"ui-callout">; words: WireText; label: WireText } | null = null;
  readonly watch: DiskWatch;
  private readonly hooks: SyncHooks;

  constructor(hooks: SyncHooks, timers: Timers = realTimers) {
    this.hooks = hooks;
    this.watch = new DiskWatch({
      version: (path) => call("editor.version", { path }),
      // `${workspace}` is Files' one folder, so a workspace path is a path of its grant.
      watchFiles: (path, onChange) => watchPaths(`disk-${String(++watchCount)}`, [watchPath(path)], () => { onChange(); }),
      changed: (path) => {
        this.send(path, "rebase");
        this.hooks.changed?.(path);
      },
      gone: (path, gone) => { this.gone(path, gone); },
      visible: () => visible(),
      ...timers,
    });
    onVisibilityChange((shown) => { this.watch.setVisible(shown); });
  }

  private get s(): Strings {
    return this.hooks.strings();
  }

  /** Sends the editor of `path` a command without arguments, if it is the one shown. */
  private send(path: string, name: "rebase" | "merge.undo" | "conflict.keepMine" | "conflict.takeTheirs"): void {
    const editor = this.hooks.editor();
    if (editor && this.hooks.current() === path) command(editor, name);
  }

  /** Another file is shown (or none): its strip and compare go; the watch follows. */
  shown(path: string | null): void {
    this.opening = null;
    // The same file shown again (Text after Rendered) is still gone: its watch does not tell it twice.
    if (this.lost?.path === path) this.lost.before = { kind: "none" };
    else this.lost = null;
    this.note = this.lost ? { kind: "deleted" } : { kind: "none" };
    this.compare = null;
    this.strip = null;
    // A text a reply was sent (sent.ts) is no file: nothing on disk to follow.
    this.watch.watch(path !== null && isSent(path) ? null : path);
  }

  /** The editor's options (`editor.options`, the notice `options`): `onDiskChange` names the words. */
  setOptions(value: unknown): void {
    const mode = (value as { onDiskChange?: unknown } | null)?.onDiskChange;
    if (mode === "ask" || mode === "merge") this.askAlways = mode === "ask";
  }

  /** Which note the strip shows: the same object while the strip would be drawn the same. */
  noteId(): object {
    return this.note;
  }

  /** The file shown is in a clash with the disk, not settled yet: a save would be refused. */
  clashing(): boolean {
    return this.note.kind === "conflict";
  }

  /** The file shown found gone from disk, and the note its deleted strip replaced. */
  private lost: { path: string; before: Note } | null = null;

  /** The file shown, opened though `file.info` found it gone, and why: until its editor says how it loaded. */
  private opening: { path: string; reason: string } | null = null;

  /**
   * `file.info` of `path` failed with `error`: true when it says the file is gone from disk, so the
   * pane tries its editor all the same. The shell's store may hold its unsaved edits (a Files tab
   * opened again after the file was deleted): the editor then says `ready` with them, and the
   * look that follows finds the file gone (the deleted strip). Else it fails to load: `openedGone`.
   */
  openGone(path: string, error: unknown): boolean {
    const why = reason(error);
    if (isSent(path) || !why.includes("file not found")) return false;
    this.opening = { path, reason: why };
    return true;
  }

  /** The editor of a file `openGone` let through loaded, or `failed`: then `fail` is told why `file.info` failed. Whether `path` was such a file. */
  openedGone(path: string, failed: string | undefined, fail: (why: string) => void): boolean {
    const o = this.opening;
    if (o === null || o.path !== path) return false;
    this.opening = null;
    if (failed !== undefined) fail(o.reason);
    return true;
  }

  /** The file shown is `path` and is gone from disk: Save writes it back first, auto save waits. */
  deleted(path: string | null = this.hooks.current()): boolean {
    return path !== null && path === this.hooks.current() && this.note.kind === "deleted";
  }

  /**
   * `path` is no longer on disk (a look found it gone, or a save was refused `gone`), or is there
   * again: the strip says so, once, and goes when it is back. Its editor keeps the text.
   */
  gone(path: string, gone: boolean): void {
    const lost = this.lost;
    if (gone === (lost?.path === path)) return;
    // Kept whichever body shows the file (Rendered too), so its editor gets the strip when shown.
    const editing = path === this.hooks.current();
    if (!gone) {
      this.lost = null;
      // The note the strip replaced comes back: a clash not settled yet still holds auto save.
      if (editing && this.note.kind === "deleted") this.set(lost?.before ?? { kind: "none" });
      return;
    }
    this.lost = { path, before: editing ? this.note : { kind: "none" } };
    toast(this.s.t("deletedToast", { name: nameOf(path) }), { id: "files-disk", tone: "warning" });
    // A compare against the disk has no disk side left.
    if (editing) this.set({ kind: "deleted" }, this.compare?.kind === "disk" ? null : this.compare);
  }

  /**
   * Writes `path`, gone from disk, back as the editor's base (`editor.recreate`), so its save then
   * finds it; a file that came back meanwhile is left as it is, and the save meets it. False, with
   * a toast, when it cannot be: the base is unknown, or the backend refused.
   */
  async recreate(path: string): Promise<boolean> {
    const base = this.watch.knownVersion(path);
    const s = this.s;
    try {
      if (base === null) throw new Error(s.t("deletedNoBase"));
      await call("editor.recreate", { path, base });
    } catch (error) {
      toast(s.t("saveFailed", { name: nameOf(path), reason: reason(error) }), { id: "files-save-failed", tone: "danger" });
      return false;
    }
    this.gone(path, false);
    return true;
  }

  /** The deleted strip's Save again: unsaved edits are saved by the pane (which writes the file back first); a clean buffer's file is written back alone. */
  private saveAgain(path: string): void {
    if (this.hooks.unsaved?.(path) === true) return this.hooks.save?.(path);
    void this.recreate(path).then((ok) => {
      if (ok) toast(this.s.t("restored", { name: nameOf(path) }), { id: "files-disk", timeoutMs: 3000 });
    });
  }

  private set(note: Note, compare: Compare | null = this.compare): void {
    this.note = note;
    this.compare = compare;
    this.hooks.redraw();
  }

  // --- The editor's events, for the file shown --------------------------------------------------

  ready(path: string, version: string): void {
    this.watch.seen(path, version);
    this.watch.poke(path);
    void this.showProposals(path);
  }

  saved(path: string, version: string): void {
    this.watch.seen(path, version);
    if (this.note.kind === "conflict" || this.note.kind === "resolved") this.set({ kind: "none" }, null);
  }

  dirty(path: string, dirty: boolean): void {
    quiet(call("editor.dirty", { path, dirty }));
    // Clean again: the merge is saved or put back, so its strip has nothing left to offer.
    if (!dirty && path === this.hooks.current() && (this.note.kind === "merged" || this.note.kind === "unmerged")) this.set({ kind: "none" });
    // The deleted strip's words and buttons follow the mark (a new note object is drawn again).
    if (this.deleted(path)) this.set({ kind: "deleted" });
  }

  merged(path: string, e: CodeEditorEvents["merged"]): void {
    this.watch.seen(path, e.version);
    this.set({ kind: "merged", count: e.changes, lines: e.lines });
    const s = this.s;
    toast(s.plural("mergedToast", e.changes, { name: nameOf(path) }), { id: "files-disk", action: { label: s.t("compare"), run: () => this.open(path, { kind: "disk" }) } });
  }

  conflict(path: string, theirs: string): void {
    this.watch.seen(path, theirs);
    this.set({ kind: "conflict" });
    const s = this.s;
    toast(s.t(this.askAlways ? "askToast" : "clashToast", { name: nameOf(path) }), { id: "files-disk", tone: "warning", action: { label: s.t("compare"), run: () => this.open(path, { kind: "disk" }) } });
  }

  resolved(path: string, e: CodeEditorEvents["resolved"]): void {
    this.watch.seen(path, e.version);
    this.set({ kind: "resolved", choice: e.choice }, null);
  }

  proposal(e: CodeEditorEvents["proposal"]): void {
    quiet(call("editor.proposal", { id: e.id, outcome: e.outcome }));
    if (e.outcome === "stale") this.set({ kind: "stale", id: e.id });
    else if (this.note.kind === "stale" && this.note.id === e.id) this.set({ kind: "none" }, null);
  }

  // --- The backend's notices -------------------------------------------------------------------

  /** `disk { path }`: Files wrote the file for the agent. */
  diskNotice(path: string): void {
    this.watch.poke(path);
  }

  /** `proposal { path }`: an agent's edit of a dirty file was held. */
  proposalNotice(path: string): void {
    if (path === this.hooks.current()) void this.showProposals(path);
  }

  private async showProposals(path: string): Promise<void> {
    let answer: unknown;
    try {
      answer = await call("editor.proposals", { path });
    } catch (e) {
      console.error("files:", e);
      return;
    }
    const editor = this.hooks.editor();
    if (!editor || this.hooks.current() !== path) return;
    const label = this.s.t("proposalLabel");
    for (const p of proposalsOf(answer)) command(editor, "proposal.show", { id: p.id, base: p.base, changes: p.changes, label });
  }

  // --- Drawing -----------------------------------------------------------------------------------

  private open(path: string, compare: Compare): void {
    if (this.hooks.current() === path) this.set(this.note, compare);
  }

  private button(label: string, press: () => void, emphasis: "high" | "low" = "low"): ElementNode {
    return el("ui-button", { size: "small", emphasis }, [label], { press });
  }

  /**
   * The Refresh button on `path` in the editor or previewed: a look at its version now. A change
   * comes in as any change on disk does; none, or a clean reload, is said in a toast (a dirty
   * buffer's merge or clash brings its own, of the same id). Nothing is said once `path` is left.
   */
  async recheck(path: string, stillShown: () => boolean, dirty: () => boolean): Promise<void> {
    const changed = await this.watch.check(path);
    if (!stillShown()) return;
    const name = nameOf(path);
    if (!changed) toast(this.s.t("fileUpToDate", { name }), { id: "files-disk", timeoutMs: 3000 });
    else if (!dirty()) toast(this.s.t("fileReloaded", { name }), { id: "files-disk", timeoutMs: 3000 });
  }

  /** The merged strip is gone from the screen (or never drawn): nothing to change in place. */
  forgetStrip(): void {
    this.strip = null;
  }

  /**
   * The pane's notice line `region`: the strip of `path` shown in the editor (`editing`), which
   * stays while its file, words and note do, so its buttons keep the focus; else `other`'s note.
   */
  noticeRecords(region: Region, path: string | null, editing: boolean, s: Strings, other: () => ElementNode | null): MutationRecord[] {
    if (path === null || !editing) {
      this.forgetStrip();
      return region.fill(other());
    }
    const key = [path, s, this.noteId()];
    // Undo the merge: the strip changes in place, so the button pressed keeps the focus.
    const inPlace = this.unmergeRecords();
    if (inPlace !== null) {
      region.rekey(key);
      return inPlace;
    }
    return region.show(key, () => this.noteNode(path));
  }

  /**
   * Once the merge is undone: the records that turn the merged strip on screen into the unmerged
   * one, keeping Undo the merge's button (now the strip's dismiss) so the keyboard focus stays on
   * it; null when there is no such strip to change (draw `noteNode` instead).
   */
  unmergeRecords(): MutationRecord[] | null {
    const drawn = this.strip;
    if (drawn === null || this.note.kind !== "unmerged") return null;
    this.strip = null;
    const s = this.s;
    // Children: words, Compare, the button; the callout's own close button goes, the pressed one stays.
    return [remove(drawn.row, 1), setProp(drawn.row, "dismissible", false), setText(drawn.words, s.t("unmergedNote")), setText(drawn.label, s.t("dismiss"))];
  }

  /** The strip, or null. */
  noteNode(path: string): ElementNode | null {
    const s = this.s;
    const n = this.note;
    const name = nameOf(path);
    const dismiss = { dismiss: () => this.set({ kind: "none" }) };
    const strip = (tone: "neutral" | "warning" | "danger" | "success", text: string, buttons: ElementNode[], dismissible = false) =>
      el("ui-callout", { tone, dismissible, dismissLabel: s.t("dismiss") }, [el("ui-text", {}, [text]), ...buttons], dismissible ? dismiss : {});
    const compare = (kind: Compare) => this.button(s.t("compare"), () => this.open(path, kind), "high");
    this.strip = null;
    switch (n.kind) {
      case "none":
        return null;
      case "merged": {
        const named = n.lines.slice(0, LINES_NAMED).map((l) => s.count(l));
        const list = s.list(n.lines.length > LINES_NAMED ? [...named, "…"] : named);
        const words = text(s.plural("mergedNote", n.count, { lines: s.plural("lines", named.length, { list }) }));
        const label = text(s.t("undoMerge"));
        // After the press this button stays and becomes the strip's dismiss (unmergeRecords), so its focus stays.
        const undo = el("ui-button", { size: "small", emphasis: "low" }, [label], {
          press: () => {
            if (this.note.kind === "merged") {
              this.send(path, "merge.undo");
              this.set({ kind: "unmerged" });
              // Replaces the merged toast (same id), which would otherwise still claim the merge.
              toast(s.t("unmergedToast", { name }), { id: "files-disk", timeoutMs: 3000 });
            } else this.set({ kind: "none" });
          },
        });
        const row = el("ui-callout", { tone: "neutral", dismissible: true, dismissLabel: s.t("dismiss") }, [el("ui-text", {}, [words]), compare({ kind: "disk" }), undo], dismiss);
        this.strip = { row, words, label };
        return row;
      }
      case "unmerged":
        return strip("neutral", s.t("unmergedNote"), [], true);
      case "conflict":
        return strip("danger", s.t(this.askAlways ? "askNote" : "clashNote", { name }), [
          compare({ kind: "disk" }),
          this.button(s.t("keepMine"), () => this.send(path, "conflict.keepMine")),
          this.button(s.t("takeTheirs"), () => this.send(path, "conflict.takeTheirs")),
        ]);
      case "resolved":
        return strip("success", s.t(n.choice === "mine" ? "keptNote" : "tookNote"), [], true);
      case "stale":
        return strip("warning", s.t("staleNote", { name }), [compare({ kind: "proposal", id: n.id })], true);
      case "deleted": {
        const unsaved = this.hooks.unsaved?.(path) === true;
        return strip("warning", s.t(unsaved ? "deletedNote" : "deletedCleanNote", { name }), [
          this.button(s.t("saveAgain"), () => this.saveAgain(path), "high"),
          this.button(s.t(unsaved ? "discardClose" : "closeTab"), () => this.hooks.discard?.(path)),
        ]);
      }
    }
  }

  /** The diff above the editor, or null. */
  compareNode(path: string): ElementNode | null {
    const c = this.compare;
    if (c === null) return null;
    const s = this.s;
    const close = () => this.set(this.note, null);
    // `fill`: the diff takes the height its column gives it, beside the editor, and its text scrolls
    // inside; its own box (70 % of the window) would spill under the editor drawn after it.
    const diff =
      c.kind === "disk"
        ? el("ui-diff", { path, mode: "resolve", fill: true, a: { label: s.t("onDisk"), source: "editor", args: atRoot({ path }) }, b: { label: s.t("yours"), doc: docId(path) } }, [], {
            hunks: ({ count }) => {
              if (count === 0) {
                toast(s.t("noDifference", { name: nameOf(path) }), { id: "files-disk", timeoutMs: 3000 });
                close();
              }
            },
          })
        : el("ui-diff", { path, mode: "view", fill: true, a: { label: s.t("agentEdit"), source: "proposal", args: { id: c.id } }, b: { label: s.t("yours"), doc: docId(path) } });
    return el("ui-stack", { gap: 1 }, [
      el("ui-row", { gap: 2, align: "center", justify: "between", ...EDGE }, [
        el("ui-text", { emphasis: "low" }, [s.t(c.kind === "disk" ? "compareDisk" : "compareProposal")]),
        el("ui-button", { size: "small", emphasis: "low", icon: "x" }, [s.t("closeCompare")], { press: close }),
      ]),
      diff,
    ]);
  }
}

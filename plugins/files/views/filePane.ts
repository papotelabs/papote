// The right side of the Files tab: the open file in `ui-code-editor`, which loads and saves the
// text itself through the backend's `editor.open`, `editor.read` and `editor.save` (the text never
// crosses this worker). Before that, `file.info` says what the path is: a binary file shows its
// type and size, a file over `maxOpenMB` its size and the limit, a folder is handed to the tree.
//
// Editing: an "Unsaved" mark and a Save button while the buffer differs from the disk; Ctrl S in
// the editor saves too. Changes on disk, a save that finds the disk changed, and an agent's edit
// of a dirty file are diskSync.ts's (decisions 2, 3 and 13): the merge and clash strips, the
// compare above the editor, the proposals. Leaving a file with unsaved edits keeps its buffer in
// the shell's store (the tree and its tab mark it); a clean one is dropped, so its tab shows the
// file as on disk when picked again, back at its place (viewState.ts), as a rendered document is.
//
// Auto save (autoSave.ts): after a delay or on focus leaving the body, the `save.run` of Ctrl S.
// Before the editor goes, the save that waits or runs is carried out first (paneSave.ts).
// Other plugins in the editor (editorExtensions.ts): the node asks Files' editor slots, takes the
// live options from Files' settings, opens a definition's file at its line (`navigate`), and an
// error that is not a save's is noted quietly, once per file.
//
// Markdown (markdown.ts): a `.md` file has a Text | Rendered switch after Save. Rendered draws
// `ui-markdown` with the file as saved (the editor's buffer does not reach the view); going to
// Rendered closes a clean document and keeps an unsaved one in the shell's store, as leaving the
// file does, and Text builds a new editor on it. Save is the editor's, so it is in Text only.
//
// Images (imagePreview.ts): `file.info` says a file is an image within `MAX_IMAGE_BYTES`. A
// raster image opens as `ui-image`, which the shell feeds from `file.image`; an SVG, which is
// text, opens in the editor with a Code | Preview switch that works as Markdown's. A change on
// disk (the disk watch) asks `file.info` again: the image's `rev` and facts follow it.
//
// PDFs (pdfPreview.ts): `file.info` says a file is a PDF within `MAX_PDF_BYTES`; it opens straight
// as `ui-pdf`, which the shell feeds from `file.pdf` a slice at a time. No editor, switch or Save;
// a change on disk moves its `rev`, as an image's. What is previewed is panePreview.ts's.
//
// The pane is its header (paneHead.ts: the path and its mark; Copy path, Save, the switch;
// Refresh), then three boxes each refilled alone: the notice line, the compare, the body. The
// editor node stays in the body while its file is shown, so focus stays on it.

import { Region, command, el, send, toast, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import { AutoSave } from "./autoSave.ts";
import { isFileInfo, isFolderInfo } from "../shared/types.ts";
import { DiskSync } from "./diskSync.ts";
import type { EditorHost } from "./editorEvents.ts";
import { EditorExtensions } from "./editorExtensions.ts";
import { previewOf } from "./imagePreview.ts";
import { PanePreview } from "./panePreview.ts";
import { pdfOf } from "./pdfPreview.ts";
import { fallbackMode, isMarkdown, modeFor } from "./markdown.ts";
import type { Mode } from "./mode.ts";
import { EDGE } from "./inset.ts";
import { editorNode } from "./paneEditor.ts";
import { PaneHead } from "./paneHead.ts";
import type { Hints, PaneHooks } from "./paneHooks.ts";
import { renderedNode } from "./paneRendered.ts";
import { PaneMarks } from "./paneMarks.ts";
import { SaveRun } from "./paneSave.ts";
import { bodyOf, messageNode, switchable, unsavedNote, type Body } from "./paneNodes.ts";
import { call } from "./root.ts";
import { renderedText } from "./savedText.ts";
import { infoOf, isAbsent, isSent } from "./sent.ts";
import type { Strings } from "./strings.ts";
import { reason } from "./util.ts";
import { Restorer } from "./viewState.ts";

export type { Hints, PaneHooks } from "./paneHooks.ts";

export class FilePane {
  /**
   * The unsaved, read-only and Markdown files' marks of each root (paneMarks.ts): the tab switches
   * roots there, the pane showing no file (`show(null)` first, at the old root, so its editor is
   * left there), and renames there; unsaved buffers stay in the shell's store under each root's ids.
   */
  readonly marks: PaneMarks;
  private readonly notice = new Region({ gap: 2, ...EDGE });
  private readonly compareBox = new Region({ gap: 2 });
  /** The editor or the message; its `blur` is focus leaving the editor (auto save on focus change). */
  private readonly body = new Region({ gap: 2 }, { blur: () => this.blurred() });
  /** The pane's header: the path, its mark, and the toolbar (Copy path, Save, the switch; Refresh). */
  private readonly head: PaneHead;
  /** The pane's node, placed by the tab. */
  readonly node: ElementNode<"ui-stack">;
  private path: string | null = null;
  private shown: Body = { kind: "none" };
  private editor: ElementNode<"ui-code-editor"> | null = null;
  /** How the Markdown or SVG file shown is drawn; null for another file. */
  private mode: Mode | null = null;
  /** The image or PDF shown, and its preview drawn (panePreview.ts). */
  private readonly previews = new PanePreview(() => this.s);
  private readOnly = false;
  /** The save running, and who waits on it. */
  private readonly saves = new SaveRun({
    path: () => this.path,
    editor: () => this.editor,
    textEditor: () => this.textEditor(),
    canAutoSave: () => this.shown.kind === "editor" && !this.readOnly && !this.sync.clashing(),
    dirty: (path) => this.dirty.has(path),
  });
  /** Rises with each file, and each rendered text, asked for, so a slow answer for an older one is dropped. */
  private ticket = 0;
  /** Brings a clean file's new editor back to its place, unless shown at a line. */
  private readonly restorer = new Restorer();
  /** Rises with each rendered document sent back to its place (the `seq` of `scrollTo`). */
  private scrollSeq = 0;

  private readonly hooks: PaneHooks;
  /** What the editor's events need of the pane (editorEvents.ts). */
  private readonly host: EditorHost;
  /** The file shown against the disk and the agent. */
  readonly sync: DiskSync;
  /** The editor's extension points: the slots, the live options, quiet errors. */
  readonly extensions: EditorExtensions;
  /** Files' `autoSave` setting at work on the file shown. */
  readonly autoSave = new AutoSave({
    save: (path) => this.saves.autoSave(path),
    schedule: (fn, ms) => setTimeout(fn, ms),
    cancel: (h) => clearTimeout(h as number),
  });

  constructor(hooks: PaneHooks) {
    this.hooks = hooks;
    this.marks = new PaneMarks(hooks.modes);
    this.head = new PaneHead(hooks.strings(), { save: () => this.saves.save(), refresh: () => void this.refresh(), mode: (mode) => this.setMode(mode), wrap: () => this.extensions.toggleWrap() });
    this.node = el("ui-stack", { gap: 2 }, [this.head.row, this.notice.node, this.compareBox.node, this.body.node]);
    this.sync = new DiskSync({
      strings: () => this.s,
      current: () => (this.shown.kind === "editor" ? this.path : null),
      editor: () => this.editor,
      redraw: () => send(...this.noticeRecords(), ...this.compareBox.fill(this.compareNode())),
      changed: (path) => void this.previewChanged(path),
    });
    // The remembered Wrap lines choice is read by the tab (`extensions.restoreWrap`) once its page is in the shell.
    this.extensions = new EditorExtensions({ editor: () => this.editor, strings: () => this.s, wrapChanged: () => this.redrawHead() });
    this.host = {
      hooks, sync: this.sync, extensions: this.extensions, restorer: this.restorer, autoSave: this.autoSave, saves: this.saves,
      strings: () => this.s,
      live: (node) => this.editor === node,
      current: () => this.path,
      setDirty: (path, dirty) => this.setDirty(path, dirty),
      lock: (path, locked, why) => this.lock(path, locked, why),
      refuse: (path, kind) => void this.refuse(path, kind),
    };
  }

  private get s(): Strings {
    return this.hooks.strings();
  }

  /** The editor's options from Files' settings: the live ones, auto save, `onDiskChange`. */
  setOptions(value: unknown): void {
    this.extensions.setOptions(value);
    this.autoSave.setOptions(value);
    this.sync.setOptions(value);
  }

  current(): string | null {
    return this.path;
  }

  /** Files whose buffer has unsaved edits, kept in the shell's store. */
  get dirty(): ReadonlySet<string> {
    return this.marks.dirty;
  }

  isReadOnly(path: string): boolean {
    return this.marks.readOnly.has(path);
  }

  /** The mode of a Markdown file or an SVG just opened: the hints, else the session's, else the default (Text for an `empty` file). */
  private chooseMode(path: string, hints: Hints, empty: boolean): void {
    if (!isMarkdown(path) && !this.previews.image) return;
    // An SVG opens as its code, and a text a reply was sent (sent.ts) as its exact text.
    this.mode = modeFor(hints, this.marks.modes.get(path), fallbackMode(this.previews.image !== null || isSent(path), empty));
    this.marks.modes.set(path, this.mode);
  }

  /**
   * Shows `path` (`null`: nothing) in the mode the hints ask, then applies `line` and `find` once
   * the editor is there (both need Text, which they choose for a Markdown file).
   */
  async show(path: string | null, hints: Hints = {}, again = false): Promise<void> {
    const refused = again || ["failed", "binary", "too-large", "absent"].includes(this.shown.kind); // opened again, not just hinted
    if (path !== null && path === this.path && !refused) {
      // A text sent (sent.ts) shown again may come with another name or day: the header says the new ones, the editor stays.
      this.saves.stay();
      send(...this.fillHead());
      if (this.mode !== null) this.setMode(modeFor(hints, this.mode));
      this.apply(hints);
      return;
    }
    // The save of the file left goes first; a file asked for while it ran is the one shown.
    const flushed = this.saves.leaving(this.autoSave);
    if (flushed && !(await flushed)) return;
    this.leave();
    this.path = path;
    this.mode = null;
    this.previews.reset();
    this.sync.shown(path);
    if (path === null) return this.draw({ kind: "none" });
    const ticket = ++this.ticket;
    this.draw({ kind: "loading" });
    try {
      const info = await infoOf(path);
      if (ticket !== this.ticket) return;
      if (isAbsent(info)) return this.draw({ kind: "absent", why: info.absent });
      if (isFolderInfo(info)) {
        this.path = null;
        this.draw({ kind: "none" });
        this.hooks.folder(path);
        return;
      }
      if (!isFileInfo(info)) throw new Error("the backend answered something else");
      // A file over `maxOpenMB` opens in the editor's window mode, read-only, a page at a time.
      // A raster image or a PDF opens straight as its preview; only an SVG, which is text, has the
      // switch. A PDF too large to show says so under the binary line, whatever its bytes.
      const pdf = pdfOf(info);
      if (pdf) {
        this.previews.pdf = pdf;
        return this.draw({ kind: "pdf" });
      }
      const image = previewOf(path, info);
      if (image && image.mime !== "image/svg+xml") {
        this.previews.image = image;
        return this.draw({ kind: "image" });
      }
      if (info.binary || info.pdf === true) return this.draw({ kind: "binary", info });
      this.previews.image = image;
      // A Markdown file opens Rendered (Text while empty), an SVG as its code, unless the address or the session says otherwise.
      this.chooseMode(path, hints, info.size === 0);
      this.draw(bodyOf(this.mode, image !== null));
      if (this.shown.kind === "rendered") void this.render(path);
      this.apply(hints);
    } catch (error) {
      if (ticket === this.ticket) this.draw({ kind: "failed", reason: reason(error) });
    }
  }

  /** Saves `path`, the file shown, in Text: true once on disk or with nothing to save (paneSave.ts). */
  saveNow(path: string): Promise<boolean> {
    return this.saves.saveNow(path);
  }

  /** Carries out the save of `path`, the file shown, that waits or runs; true when no unsaved edit is left (paneSave.ts). */
  flushed(path: string): Promise<boolean> {
    return this.saves.flushed(path, this.autoSave);
  }

  /** While `ask` asks about the unsaved edits of the file shown, no auto save of it starts (paneSave.ts). */
  asking<T>(ask: () => Promise<T>): Promise<T> {
    return this.saves.asking(ask);
  }

  /**
   * Drops the unsaved edits of `path`, the file shown, before its tab closes: the editor stays drawn
   * until the next file, and is not named again. With no editor (a file gone whose edits the shell
   * kept), only its mark goes. True when an editor dropped them.
   */
  discard(path: string): boolean {
    const editor = this.path === path ? this.textEditor() : null;
    if (editor) command(editor, "doc.close");
    if (editor) this.editor = null;
    this.setDirty(path, false);
    return editor !== null && editor !== undefined;
  }

  /** Puts the cursor of the file shown at `line` (1-based) and `col` (0-based), in the middle of the screen. False when no editor shows it. */
  revealAt(line: number, col: number): boolean {
    if (this.shown.kind !== "editor" || !this.editor) return false;
    // A place asked for wins over the one remembered.
    this.restorer.cancel();
    command(this.editor, "reveal", { line, col, align: "center" });
    return true;
  }

  /** Sends the editor shown a command that acts on its text (`format.run`, `rename.run`, `actions.run`). False when no editor shows a file. */
  editorCommand(name: "format.run" | "rename.run" | "actions.run", args: Record<string, unknown>): boolean {
    if (this.shown.kind !== "editor" || !this.editor) return false;
    command(this.editor, name, args);
    return true;
  }

  /** The editor of `path` when it is the file shown in Text (`apply` can be sent to it); else null. */
  editorOf(path: string): ElementNode<"ui-code-editor"> | null {
    return this.path === path && this.shown.kind === "editor" ? this.editor : null;
  }

  /** The editor of the file shown, in Text; none for a file the editor does not show. */
  private textEditor(): ElementNode<"ui-code-editor"> | null {
    if (switchable(this.shown)) this.setMode("text");
    return this.editor;
  }

  /** Focus left the body: the editor shown, if it was there. */
  private blurred(): void {
    if (this.path !== null && this.shown.kind === "editor") this.autoSave.blurred(this.path);
  }

  /**
   * Shows the Markdown file in `mode`. Leaving Text closes a clean document and keeps an unsaved
   * one in the shell's store (`leave`) before the editor node is removed; Text builds a new
   * editor, which takes the kept buffer back. The switch stays (only its value is set). Rendered
   * draws the file as saved: the save that waits or runs goes first, unless `flushed` already.
   */
  setMode(mode: Mode, flushed = false): void {
    const path = this.path;
    if (path === null || this.mode === null || mode === this.mode) return;
    if (!switchable(this.shown)) return;
    const wait = flushed ? null : this.saves.leaving(this.autoSave, true);
    if (wait) return void wait.then((still) => { if (still) this.setMode(mode, true); });
    this.leave();
    this.mode = mode;
    this.marks.modes.set(path, mode);
    this.shown = bodyOf(mode, this.previews.image !== null);
    this.readOnly = false;
    this.sync.shown(path);
    send(
      ...this.fillHead(),
      ...this.noticeRecords(),
      ...this.compareBox.fill(null),
      ...this.body.fill(this.bodyNode()),
      ...this.head.switchValue(mode),
    );
    if (this.shown.kind === "rendered") void this.render(path);
    // The SVG may have changed while its code was shown: the facts follow the disk.
    if (this.shown.kind === "image") void this.previewChanged(path);
  }

  /** The words changed: draw the head, the notice and the body again (not the editor, the document nor the preview). */
  relabel(): void {
    send(...this.fillHead(true), ...this.head.relabelSwitch(this.previews.image !== null, this.s), ...this.noticeRecords(), ...this.compareBox.fill(this.compareNode()));
    const b = this.shown;
    if (b.kind === "image" || b.kind === "pdf") send(...this.previews.relabel());
    else if (b.kind !== "editor" && !(b.kind === "rendered" && b.text !== null)) send(...this.body.fill(this.bodyNode()));
  }

  /**
   * The image or PDF shown changed on disk, or an SVG's Preview was chosen: `file.info` again, so
   * its `rev` and facts follow. One that is no longer what it was is opened again (an SVG in the
   * editor already shown only loses its switch): panePreview.ts's `changed`.
   */
  private previewChanged(path: string): Promise<void> {
    const ticket = this.ticket;
    return this.previews.changed(path, {
      still: () => ticket === this.ticket && this.path === path,
      kind: () => this.shown.kind,
      reopen: () => void this.show(path, {}, true),
      unswitch: () => { this.mode = null; send(...this.head.switchRecords(null, false, this.s)); },
      update: (version, records) => { this.sync.watch.seen(path, version); send(...records); },
    });
  }

  /** Loads the saved text of the Markdown file and draws it, unless the pane moved on meanwhile. */
  private async render(path: string): Promise<void> {
    const ticket = ++this.ticket;
    try {
      const text = await renderedText(path);
      if (ticket !== this.ticket || this.path !== path || this.shown.kind !== "rendered") return;
      this.shown = { kind: "rendered", text };
      send(...this.body.fill(this.bodyNode()));
    } catch (error) {
      if (ticket === this.ticket && this.path === path && this.shown.kind === "rendered") this.draw({ kind: "failed", reason: reason(error) });
    }
  }

  private apply(hints: Hints): void {
    if (!this.editor) return;
    // A line or a search asked for wins over the place remembered.
    if (hints.line || hints.find !== undefined) this.restorer.cancel();
    if (hints.line) command(this.editor, "reveal", { line: hints.line.from, to: hints.line.to, ring: true });
    if (hints.find !== undefined) command(this.editor, "find.open", { query: hints.find });
  }

  /**
   * The editor goes: a clean document is dropped from the store, an unsaved one is kept. Runs while
   * the editor is still in the tree: once the body is redrawn, the node is removed and the SDK
   * throws for any command sent to it. Its save was waited for before (`leaving`): one still
   * running goes on unheard, and no delayed one waits any more.
   */
  private leave(): void {
    this.saves.done(false);
    this.autoSave.stop();
    this.restorer.cancel();
    if (this.editor && this.path && !this.dirty.has(this.path)) command(this.editor, "doc.close");
    this.editor = null;
    this.previews.left();
  }

  /** Redraws the pane; an editor still shown is left first, so no field keeps a removed node. */
  private draw(body: Body): void {
    this.leave();
    this.shown = body;
    this.readOnly = false;
    send(
      ...this.fillHead(),
      ...this.head.switchRecords(switchable(body) ? this.mode : null, this.previews.image !== null, this.s),
      ...this.noticeRecords(),
      ...this.compareBox.fill(this.compareNode()),
      ...this.body.fill(this.bodyNode()),
    );
  }

  private redrawHead(): void {
    send(...this.fillHead(), ...this.noticeRecords());
  }

  /** Updates the header (paneHead.ts): Save is shown while the file is edited in Text. `rebuild`: for new words. */
  private fillHead(rebuild = false): MutationRecord[] {
    const path = this.path;
    const state = { path, readOnly: this.readOnly, dirty: path !== null && this.dirty.has(path), editing: this.shown.kind === "editor", wrap: this.extensions.wrapped };
    return this.head.records(state, this.s, rebuild);
  }

  /**
   * The Refresh button: the file shown is read from disk again. In the editor or previewed, a look
   * at its version now (`DiskSync.recheck`); a rendered document is read again; a refused or failed
   * file is opened again, as is a preview behind the disk or a PDF that could not be read.
   */
  async refresh(): Promise<void> {
    const path = this.path;
    const kind = this.shown.kind;
    if (path === null) return;
    const preview = kind === "image" || kind === "pdf";
    if (preview && this.previews.retry) await this.show(path, {}, true);
    // An image's or a PDF's change comes back through `previewChanged`, which fetches it again.
    else if (kind === "editor" || preview) await this.sync.recheck(path, () => this.path === path, () => this.dirty.has(path));
    else if (kind === "rendered") await this.render(path);
    else if (kind === "binary" || kind === "too-large" || kind === "failed") await this.show(path);
  }

  /** The notice line; the strip of the editor shown stays while its file, words and note do, so its buttons keep the focus. */
  private noticeRecords(): MutationRecord[] {
    // Not in the editor: Rendered with unsaved edits says they are not shown.
    const other = () => (this.path !== null && this.dirty.has(this.path) ? unsavedNote(this.s, this.shown) : null);
    return this.sync.noticeRecords(this.notice, this.path, this.shown.kind === "editor", this.s, other);
  }

  /** The compare above the editor, while one is open. */
  private compareNode(): ElementNode | null {
    return this.path !== null && this.shown.kind === "editor" ? this.sync.compareNode(this.path) : null;
  }

  private bodyNode(): ElementNode {
    const path = this.path;
    const b = this.shown;
    if (path !== null && b.kind === "editor") return this.editorNode(path);
    if (path !== null && b.kind === "rendered" && b.text !== null) return this.renderedNode(path, b.text);
    // The image or PDF previewed; its version is the one the disk watch compares with.
    const preview = path !== null && (b.kind === "image" || b.kind === "pdf") ? this.previews.node(path, b.kind) : null;
    if (path !== null && preview) {
      this.sync.watch.seen(path, preview.version);
      return preview.node;
    }
    return messageNode(this.s, path, b) as ElementNode;
  }

  /** The rendered document, sent back to where it was last shown Rendered (viewState.ts). */
  private renderedNode(path: string, text: string): ElementNode<"ui-markdown"> {
    return renderedNode(path, text, this.hooks.views, () => ++this.scrollSeq, (p, anchor) => this.hooks.link(p, anchor));
  }

  private editorNode(path: string): ElementNode<"ui-code-editor"> {
    // A clean document was closed when left: it opens at the top unless sent back. An unsaved one
    // kept its place in the shell's store, unless the shell kept its text alone, over a reload.
    this.restorer.arm(this.dirty.has(path) && !this.marks.cold(path) ? null : path);
    this.editor = editorNode(this.host, path, this.extensions.props());
    return this.editor;
  }

  /** `path` opened read-only (`locked`): its tab keeps the lock; `why` (not UTF-8, a line too long) is said once. */
  private lock(path: string, locked: boolean, why?: string): void {
    if (this.marks.setReadOnly(path, locked)) this.hooks.marksChanged();
    if (locked && this.path === path && !this.readOnly) {
      this.readOnly = true;
      this.redrawHead();
      if (why !== undefined) toast(why, { id: "files-read-only" });
    }
  }

  /** The editor refused the file shown (binary, or over `maxOpenMB`): `file.info` gives what the message says. */
  private async refuse(path: string, kind: "binary" | "too-large"): Promise<void> {
    const ticket = ++this.ticket;
    try {
      const info = await call<unknown>("file.info", { path });
      if (ticket !== this.ticket) return;
      if (!isFileInfo(info)) throw new Error("the backend answered something else");
      this.draw({ kind, info });
    } catch (error) {
      if (ticket === this.ticket) this.draw({ kind: "failed", reason: reason(error) });
    }
  }

  /** The unsaved mark of `path`; answers whether it changed. */
  private setDirty(path: string, dirty: boolean): boolean {
    if (!this.marks.setDirty(path, dirty)) return false;
    this.sync.dirty(path, dirty);
    this.hooks.marksChanged();
    if (this.path === path) this.redrawHead();
    return true;
  }
}

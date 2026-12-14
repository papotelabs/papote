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
// The pane is its header (paneHead.ts: the path and its mark; Copy path, Save, the switch;
// Refresh), then three boxes each refilled alone: the notice line, the compare, the body. The
// editor node stays in the body while its file is shown, so focus stays on it.

import { Region, command, el, send, toast, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import { AutoSave, type SaveAttempt } from "./autoSave.ts";
import { isFileInfo, isFolderInfo, type PreviewInfo } from "../shared/types.ts";
import { moved, nameOf, within, type Lines } from "./address.ts";
import { DiskSync } from "./diskSync.ts";
import { editorEvents, type EditorHost } from "./editorEvents.ts";
import { EditorExtensions } from "./editorExtensions.ts";
import { ImagePreview, previewOf } from "./imagePreview.ts";
import { DEFAULT_MODE, isMarkdown, linkTarget, modeFor, ModeMemory, SVG_DEFAULT_MODE, type ModeHints } from "./markdown.ts";
import type { Mode } from "./mode.ts";
import { EDGE } from "./inset.ts";
import { PaneHead } from "./paneHead.ts";
import { messageNode, switchable, unsavedNote, type Body } from "./paneNodes.ts";
import { call, docId, editorSource } from "./root.ts";
import { savedText } from "./savedText.ts";
import type { Strings } from "./strings.ts";
import { reason } from "./util.ts";
import { renderedScroll, Restorer, textKey, type ViewMemory } from "./viewState.ts";

/** What the pane needs from the tab. */
export interface PaneHooks {
  /** A file's marks changed: its unsaved edits, or its being read-only. */
  marksChanged(): void;
  /** The address named a folder: the tree reveals it. */
  folder(path: string): void;
  /** A link followed in a rendered document, to a workspace path (`anchor`: its decoded fragment). */
  link(path: string, anchor?: string): void;
  /** Go to definition in the editor: open `path` at `line`. */
  navigate(path: string, line?: number): void;
  /** Find references in the editor answered (even with none): the References side shows `found`. */
  references(found: unknown): void;
  strings(): Strings;
  /** Where each open file's editor was, to bring a clean one back there (viewState.ts). */
  views: ViewMemory;
}

/** What the address asks of the file shown. */
export interface Hints extends ModeHints {
  line?: Lines;
  find?: string;
}

export class FilePane {
  /** Files whose buffer has unsaved edits, kept in the shell's store. */
  dirty = new Set<string>();
  /** The unsaved files and the read-only ones of the roots not shown, by root key (root.ts). */
  private readonly otherRoots = new Map<string, { dirty: Set<string>; readOnly: Set<string> }>();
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
  /** The file shown, while it is an image to preview (a raster image, or an SVG with its switch). */
  private image: PreviewInfo | null = null;
  /** The image drawn, while the body shows one. */
  private preview: ImagePreview | null = null;
  private readonly modes = new ModeMemory();
  private readOnly = false;
  /** Files shown read-only (not UTF-8), so their tabs keep the lock while another is shown. */
  private readOnlyFiles = new Set<string>();
  /** Waiting on the save of the file shown (`saveNow`): told true once saved, false when refused. */
  private saving: ((ok: boolean) => void)[] = [];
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
  /** The file whose save runs, so an error then is the save's; any other is not. */
  private saveRunning: string | null = null;
  /** The save running is an auto save: no "Saved" toast. */
  private saveAuto = false;
  /** Files' `autoSave` setting at work on the file shown. */
  readonly autoSave = new AutoSave({
    save: (path) => this.autoSaveNow(path),
    schedule: (fn, ms) => setTimeout(fn, ms),
    cancel: (h) => clearTimeout(h as number),
  });

  constructor(hooks: PaneHooks) {
    this.hooks = hooks;
    this.head = new PaneHead(hooks.strings(), { save: () => this.save(), refresh: () => void this.refresh(), mode: (mode) => this.setMode(mode) });
    this.node = el("ui-stack", { gap: 2 }, [this.head.row, this.notice.node, this.compareBox.node, this.body.node]);
    this.sync = new DiskSync({
      strings: () => this.s,
      current: () => (this.shown.kind === "editor" ? this.path : null),
      editor: () => this.editor,
      redraw: () => send(...this.noticeRecords(), ...this.compareBox.fill(this.compareNode())),
      changed: (path) => void this.imageChanged(path),
    });
    this.extensions = new EditorExtensions({ editor: () => this.editor, strings: () => this.s });
    this.host = {
      hooks, sync: this.sync, extensions: this.extensions, restorer: this.restorer, autoSave: this.autoSave,
      strings: () => this.s,
      live: (node) => this.editor === node,
      current: () => this.path,
      save: (node, path) => this.runSave(node, path),
      setDirty: (path, dirty) => this.setDirty(path, dirty),
      saveAuto: () => this.saveAuto,
      saveRunning: () => this.saveRunning,
      saveDone: (ok) => this.saveDone(ok),
      lock: (path, locked, encoding) => this.lock(path, locked, encoding),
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

  isReadOnly(path: string): boolean {
    return this.readOnlyFiles.has(path);
  }

  /**
   * The tab shows the root `to` instead of `from` (root keys, root.ts), the pane showing no file
   * (`show(null)` first, at the old root, so its editor is left there): each root keeps its own
   * unsaved files, whose buffers stay in the shell's store under the root's document ids.
   */
  showRoot(from: string, to: string): void {
    this.otherRoots.set(from, { dirty: this.dirty, readOnly: this.readOnlyFiles });
    const kept = this.otherRoots.get(to);
    this.otherRoots.delete(to);
    this.dirty = kept?.dirty ?? new Set<string>();
    this.readOnlyFiles = kept?.readOnly ?? new Set<string>();
  }

  /** The unsaved files of a root not shown. */
  dirtyAt(key: string): ReadonlySet<string> {
    return this.otherRoots.get(key)?.dirty ?? new Set<string>();
  }

  /** A file or folder was renamed or moved: its Markdown files keep their modes, its files their lock. */
  renamed(from: string, to: string): void {
    this.modes.moved(from, to);
    for (const p of [...this.readOnlyFiles]) {
      if (within(p, from)) {
        this.readOnlyFiles.delete(p);
        this.readOnlyFiles.add(moved(p, from, to));
      }
    }
  }

  /** The mode of a Markdown file or an SVG just opened: the hints, else the session's, else the default. */
  private chooseMode(path: string, hints: Hints): void {
    if (!isMarkdown(path) && !this.image) return;
    this.mode = modeFor(hints, this.modes.get(path), this.image ? SVG_DEFAULT_MODE : DEFAULT_MODE);
    this.modes.set(path, this.mode);
  }

  /**
   * Shows `path` (`null`: nothing) in the mode the hints ask, then applies `line` and `find` once
   * the editor is there (both need Text, which they choose for a Markdown file).
   */
  async show(path: string | null, hints: Hints = {}, again = false): Promise<void> {
    const refused = again || ["failed", "binary", "too-large"].includes(this.shown.kind); // opened again, not just hinted
    if (path !== null && path === this.path && !refused) {
      if (this.mode !== null) this.setMode(modeFor(hints, this.mode));
      this.apply(hints);
      return;
    }
    this.leave();
    this.path = path;
    this.mode = null;
    this.image = null;
    this.sync.shown(path);
    if (path === null) return this.draw({ kind: "none" });
    const ticket = ++this.ticket;
    this.draw({ kind: "loading" });
    try {
      const info = await call<unknown>("file.info", { path });
      if (ticket !== this.ticket) return;
      if (isFolderInfo(info)) {
        this.path = null;
        this.draw({ kind: "none" });
        this.hooks.folder(path);
        return;
      }
      if (!isFileInfo(info)) throw new Error("the backend answered something else");
      // A file over `maxOpenMB` opens in the editor's window mode, read-only, a page at a time.
      // A raster image opens straight as its preview; only an SVG, which is text, has the switch.
      const image = previewOf(path, info);
      if (image && image.mime !== "image/svg+xml") {
        this.image = image;
        return this.draw({ kind: "image" });
      }
      if (info.binary) return this.draw({ kind: "binary", info });
      this.image = image;
      // A Markdown file opens Rendered, an SVG as its code, unless the address or the session says otherwise.
      this.chooseMode(path, hints);
      this.draw(this.modeBody());
      if (this.shown.kind === "rendered") void this.render(path);
      this.apply(hints);
    } catch (error) {
      if (ticket === this.ticket) this.draw({ kind: "failed", reason: reason(error) });
    }
  }

  save(): void {
    if (this.editor && this.path && this.dirty.has(this.path)) this.runSave(this.editor, this.path);
  }

  /**
   * Saves the file shown, in Text (a Markdown file shown Rendered goes to Text, where its editor
   * is): true once on disk or when there was nothing to save, false when the save was refused
   * (changed on disk) or failed, or there is no editor to save with.
   */
  saveNow(): Promise<boolean> {
    const editor = this.textEditor();
    const path = this.path;
    if (path === null || !this.dirty.has(path)) return Promise.resolve(true);
    if (!editor) return Promise.resolve(false);
    this.runSave(editor, path);
    return new Promise((resolve) => this.saving.push(resolve));
  }

  /**
   * Drops the unsaved edits of the file shown from the shell's store, before its tab closes: the
   * editor stays drawn until the pane shows the next file, and is not named again.
   */
  discard(): void {
    const editor = this.textEditor();
    const path = this.path;
    if (path === null || !editor) return;
    command(editor, "doc.close");
    this.editor = null;
    this.setDirty(path, false);
  }

  /** The editor of the file shown, in Text; none for a file the editor does not show. */
  private textEditor(): ElementNode<"ui-code-editor"> | null {
    if (switchable(this.shown)) this.setMode("text");
    return this.editor;
  }

  private runSave(editor: ElementNode<"ui-code-editor">, path: string, auto = false): void {
    this.saveRunning = path;
    this.saveAuto = auto;
    command(editor, "save.run");
  }

  /** An auto save of `path`, if it may run now (autoSave.ts). */
  private autoSaveNow(path: string): SaveAttempt {
    const editor = this.editor;
    if (!editor || this.path !== path || this.shown.kind !== "editor" || this.readOnly) return "skipped";
    // A clash with the disk is the person's to settle: a save would only be refused again.
    if (!this.dirty.has(path) || this.sync.clashing()) return "skipped";
    if (this.saveRunning === path) return "busy";
    this.runSave(editor, path, true);
    return "started";
  }

  /** Focus left the body: the editor shown, if it was there. */
  private blurred(): void {
    if (this.path !== null && this.shown.kind === "editor") this.autoSave.blurred(this.path);
  }

  /** Tells those waiting on a save how it went. */
  private saveDone(ok: boolean): void {
    this.saveRunning = null;
    this.saveAuto = false;
    const waiting = this.saving;
    this.saving = [];
    for (const tell of waiting) tell(ok);
  }

  /**
   * Shows the Markdown file in `mode`. Leaving Text closes a clean document and keeps an unsaved
   * one in the shell's store (`leave`) before the editor node is removed; Text builds a new
   * editor, which takes the kept buffer back. The switch stays (only its value is set).
   */
  setMode(mode: Mode): void {
    const path = this.path;
    if (path === null || this.mode === null || mode === this.mode) return;
    if (!switchable(this.shown)) return;
    this.leave();
    this.mode = mode;
    this.modes.set(path, mode);
    this.shown = this.modeBody();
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
    if (this.shown.kind === "image") void this.imageChanged(path);
  }

  /** A Markdown file Rendered, an SVG as its Preview (`image` set), else the editor: the body of `this.mode`. */
  private modeBody(): Body {
    if (this.mode !== "rendered") return { kind: "editor" };
    return this.image ? { kind: "image" } : { kind: "rendered", text: null };
  }

  /** The words changed: draw the head, the notice and the body again (not the editor, the document nor the image). */
  relabel(): void {
    send(...this.fillHead(true), ...this.head.relabelSwitch(this.image !== null, this.s), ...this.noticeRecords(), ...this.compareBox.fill(this.compareNode()));
    const b = this.shown;
    if (b.kind === "image") send(...(this.preview?.relabel() ?? []));
    else if (b.kind !== "editor" && !(b.kind === "rendered" && b.text !== null)) send(...this.body.fill(this.bodyNode()));
  }

  /**
   * The image shown changed on disk, or its Preview was chosen: `file.info` again, so its `rev`
   * and facts follow. One that is no longer an image to preview is opened again (in the editor
   * already shown, the switch only goes).
   */
  private async imageChanged(path: string): Promise<void> {
    if (this.path !== path || this.image === null) return;
    const ticket = this.ticket;
    let info: unknown;
    try {
      info = await call<unknown>("file.info", { path });
    } catch {
      return; // Gone or unreadable: the next look says so, as for any file shown.
    }
    if (ticket !== this.ticket || this.path !== path || this.image === null) return;
    const next = isFileInfo(info) ? previewOf(path, info) : null;
    const svg = (i: PreviewInfo) => i.mime === "image/svg+xml";
    // Now an SVG, or no longer one: it opens again as what it is.
    if (next !== null && svg(next) !== svg(this.image)) return void this.show(path, {}, true);
    if (next === null) {
      if (this.shown.kind === "image") return void this.show(path, {}, true);
      this.image = null;
      this.mode = null;
      send(...this.head.switchRecords(null, false, this.s));
      return;
    }
    this.image = next;
    if (this.shown.kind === "image" && this.preview) {
      this.sync.watch.seen(path, next.version);
      send(...this.preview.update(next));
    }
  }

  /** Loads the saved text of the Markdown file and draws it, unless the pane moved on meanwhile. */
  private async render(path: string): Promise<void> {
    const ticket = ++this.ticket;
    try {
      const text = await savedText(path);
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
   * throws for any command sent to it.
   */
  private leave(): void {
    this.saveDone(false);
    this.autoSave.stop();
    this.restorer.cancel();
    if (this.editor && this.path && !this.dirty.has(this.path)) command(this.editor, "doc.close");
    this.editor = null;
    this.preview = null;
  }

  /** Redraws the pane; an editor still shown is left first, so no field keeps a removed node. */
  private draw(body: Body): void {
    this.leave();
    this.shown = body;
    this.readOnly = false;
    send(
      ...this.fillHead(),
      ...this.head.switchRecords(switchable(body) ? this.mode : null, this.image !== null, this.s),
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
    const state = { path, readOnly: this.readOnly, dirty: path !== null && this.dirty.has(path), editing: this.shown.kind === "editor" };
    return this.head.records(state, this.s, rebuild);
  }

  /**
   * The Refresh button: the file shown is read from disk again. In the editor, a look at its
   * version now: a change is brought in as any change on disk is (a clean buffer reloads, a dirty
   * one merges or asks); none says so in a toast. A rendered document is read again; a refused or
   * failed file is opened again.
   */
  async refresh(): Promise<void> {
    const path = this.path;
    if (path === null) return;
    const s = this.s;
    const name = nameOf(path);
    switch (this.shown.kind) {
      // An image's change comes back through `imageChanged`, which fetches it again.
      case "editor":
      case "image": {
        const changed = await this.sync.watch.check(path);
        if (this.path !== path) return;
        // A dirty buffer's merge or clash brings its own toast (same id), so only a clean reload is said here.
        if (!changed) toast(s.t("fileUpToDate", { name }), { id: "files-disk", timeoutMs: 3000 });
        else if (!this.dirty.has(path)) toast(s.t("fileReloaded", { name }), { id: "files-disk", timeoutMs: 3000 });
        return;
      }
      case "rendered":
        await this.render(path);
        return;
      case "binary":
      case "too-large":
      case "failed":
        await this.show(path);
        return;
      case "none":
      case "loading":
        return;
    }
  }

  /** The notice line; the strip of the editor shown stays while its file, words and note do, so its buttons keep the focus. */
  private noticeRecords(): MutationRecord[] {
    if (this.path === null || this.shown.kind !== "editor") {
      this.sync.forgetStrip();
      return this.notice.fill(this.noticeNode());
    }
    const key = [this.path, this.s, this.sync.noteId()];
    // Undo the merge: the strip changes in place, so the button pressed keeps the focus.
    const inPlace = this.sync.unmergeRecords();
    if (inPlace !== null) {
      this.notice.rekey(key);
      return inPlace;
    }
    return this.notice.show(key, () => this.noticeNode());
  }

  /** Rendered with unsaved edits: they are not shown. Text: the strip of a change on disk or a proposal. */
  private noticeNode(): ElementNode | null {
    const path = this.path;
    if (path === null) return null;
    if (this.shown.kind === "editor") return this.sync.noteNode(path);
    return this.dirty.has(path) ? unsavedNote(this.s, this.shown) : null;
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
    if (path !== null && b.kind === "image" && this.image) return this.previewNode(path, this.image);
    return messageNode(this.s, path, b) as ElementNode;
  }

  /** The image previewed; its version is the one the disk watch compares with. */
  private previewNode(path: string, info: PreviewInfo): ElementNode {
    this.sync.watch.seen(path, info.version);
    this.preview = new ImagePreview(path, info, () => this.s);
    return this.preview.node;
  }

  /** The rendered document, sent back to where it was last shown Rendered (viewState.ts). */
  private renderedNode(path: string, text: string): ElementNode<"ui-markdown"> {
    const key = textKey(text);
    const back = renderedScroll(this.hooks.views.get(path), key);
    return el("ui-markdown", { text, path, ...(back ? { scrollTo: { ...back, seq: ++this.scrollSeq } } : {}) }, [], {
      link: (payload) => {
        const target = linkTarget(payload);
        if (target.kind === "path") this.hooks.link(target.path, target.anchor);
      },
      scroll: (place) => this.hooks.views.renderedScrolled(path, key, place),
    });
  }

  private editorNode(path: string): ElementNode<"ui-code-editor"> {
    // A clean document was closed when left: it opens at the top unless sent back. An unsaved one
    // kept its place in the shell's store. `menu` names the selection's place (the prepared
    // conversations of plugin.json): the shell gives its facts, the selected text included.
    this.restorer.arm(this.dirty.has(path) ? null : path);
    const node: ElementNode<"ui-code-editor"> = el(
      "ui-code-editor",
      { doc: docId(path), path, source: editorSource(), menu: "files.editor-selection", ...this.extensions.props() },
      [],
      editorEvents(this.host, path, () => node),
    );
    this.editor = node;
    return node;
  }

  /** `path` opened read-only (`locked`): its tab keeps the lock; a file not UTF-8 says so once. */
  private lock(path: string, locked: boolean, encoding?: string): void {
    if (locked !== this.readOnlyFiles.has(path)) {
      if (locked) this.readOnlyFiles.add(path);
      else this.readOnlyFiles.delete(path);
      this.hooks.marksChanged();
    }
    if (locked && this.path === path && !this.readOnly) {
      this.readOnly = true;
      this.redrawHead();
      if (encoding !== undefined) toast(this.s.t("notUtf8", { encoding }), { id: "files-read-only" });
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

  private setDirty(path: string, dirty: boolean): void {
    const was = this.dirty.has(path);
    if (dirty) this.dirty.add(path);
    else this.dirty.delete(path);
    if (was === dirty) return;
    this.sync.dirty(path, dirty);
    this.hooks.marksChanged();
    if (this.path === path) this.redrawHead();
  }
}

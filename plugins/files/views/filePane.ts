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
// The pane is six boxes, each refilled alone: the head (path, marks), Save, the switch, the
// notice line, the compare, the body. The editor node stays in the body while its file is shown,
// Save and the switch while theirs are, so focus stays on them. The path is plain text, not a
// heading: a rendered document brings its own headings, a README's `#` an h1.

import { Region, call, command, el, send, setProp, toast, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import { AutoSave, type SaveAttempt } from "./autoSave.ts";
import { EDITOR_SOURCE, isFileInfo, isFolderInfo } from "../shared/types.ts";
import { moved, nameOf, within, type Lines } from "./address.ts";
import { DiskSync } from "./diskSync.ts";
import { editorEvents, type EditorHost } from "./editorEvents.ts";
import { EditorExtensions } from "./editorExtensions.ts";
import { isMarkdown, linkTarget, modeFor, ModeMemory, type ModeHints } from "./markdown.ts";
import { isMode, type Mode } from "./mode.ts";
import { HeadMenu } from "./headMenu.ts";
import { EDGE, HEAD } from "./inset.ts";
import { headNode, messageNode, modeOptions, type Body } from "./paneNodes.ts";
import { SaveButton } from "./saveButton.ts";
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
  readonly dirty = new Set<string>();
  private readonly head = new Region({ gap: 2 });
  private readonly saveButton = new SaveButton();
  private readonly switchBox = new Region({ gap: 2 });
  /** The Refresh button, while a file is shown (kept while it is, so its focus stays). */
  private readonly refreshBox = new Region({ gap: 0 });
  private readonly notice = new Region({ gap: 2, ...EDGE });
  private readonly compareBox = new Region({ gap: 2 });
  /** The editor or the message; its `blur` is focus leaving the editor (auto save on focus change). */
  private readonly body = new Region({ gap: 2 }, { blur: () => this.blurred() });
  /** The header row, the place `files.editor` of the file shown (headMenu.ts). */
  private readonly headMenu = new HeadMenu(
    // The file name on the left; Save, then the Text | Rendered switch, grouped at the right end.
    el("ui-row", { gap: 2, align: "center", wrap: true, justify: "between", ...HEAD }, [
      this.head.node,
      el("ui-row", { gap: 1, align: "center" }, [this.saveButton.box.node, this.switchBox.node, this.refreshBox.node]),
    ]),
  );
  /** The pane's node, placed by the tab. */
  readonly node = el("ui-stack", { gap: 2 }, [this.headMenu.row, this.notice.node, this.compareBox.node, this.body.node]);
  private path: string | null = null;
  private shown: Body = { kind: "none" };
  private editor: ElementNode<"ui-code-editor"> | null = null;
  /** The Text | Rendered switch, while a Markdown file is shown. */
  private switcher: ElementNode<"ui-segmented"> | null = null;
  /** How the Markdown file shown is drawn; null for another file. */
  private mode: Mode | null = null;
  private readonly modes = new ModeMemory();
  private readOnly = false;
  /** Files shown read-only (not UTF-8), so their tabs keep the lock while another is shown. */
  private readonly readOnlyFiles = new Set<string>();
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
    this.sync = new DiskSync({
      strings: () => this.s,
      current: () => (this.shown.kind === "editor" ? this.path : null),
      editor: () => this.editor,
      redraw: () => send(...this.noticeRecords(), ...this.compareBox.fill(this.compareNode())),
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

  /**
   * Shows `path` (`null`: nothing) in the mode the hints ask, then applies `line` and `find` once
   * the editor is there (both need Text, which they choose for a Markdown file).
   */
  async show(path: string | null, hints: Hints = {}): Promise<void> {
    const refused = ["failed", "binary", "too-large"].includes(this.shown.kind); // opened again, not just hinted
    if (path !== null && path === this.path && !refused) {
      if (this.mode !== null) this.setMode(modeFor(hints, this.mode));
      this.apply(hints);
      return;
    }
    this.leave();
    this.path = path;
    this.mode = null;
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
      if (info.binary) return this.draw({ kind: "binary", info });
      if (isMarkdown(path)) {
        this.mode = modeFor(hints, this.modes.get(path));
        this.modes.set(path, this.mode);
      }
      this.draw(this.mode === "rendered" ? { kind: "rendered", text: null } : { kind: "editor" });
      if (this.mode === "rendered") void this.render(path);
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
    if (this.shown.kind === "rendered") this.setMode("text");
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
    if (this.shown.kind !== "editor" && this.shown.kind !== "rendered") return;
    this.leave();
    this.mode = mode;
    this.modes.set(path, mode);
    this.shown = mode === "rendered" ? { kind: "rendered", text: null } : { kind: "editor" };
    this.readOnly = false;
    this.sync.shown(path);
    send(
      ...this.fillHead(),
      ...this.noticeRecords(),
      ...this.compareBox.fill(null),
      ...this.body.fill(this.bodyNode()),
      ...(this.switcher ? [setProp(this.switcher, "value", mode)] : []),
    );
    if (mode === "rendered") void this.render(path);
  }

  /** The words changed: draw the head, the notice and the body again (not the editor nor the document). */
  relabel(): void {
    send(...this.fillHead(true), ...this.noticeRecords(), ...this.compareBox.fill(this.compareNode()));
    if (this.switcher) send(setProp(this.switcher, "label", this.s.t("modeLabel")), setProp(this.switcher, "options", modeOptions(this.s)));
    const b = this.shown;
    if (b.kind !== "editor" && !(b.kind === "rendered" && b.text !== null)) send(...this.body.fill(this.bodyNode()));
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
  }

  /** Redraws the pane; an editor still shown is left first, so no field keeps a removed node. */
  private draw(body: Body): void {
    this.leave();
    this.shown = body;
    this.readOnly = false;
    send(
      ...this.fillHead(),
      ...this.switchBox.fill(this.switchNode()),
      ...this.noticeRecords(),
      ...this.compareBox.fill(this.compareNode()),
      ...this.body.fill(this.bodyNode()),
    );
  }

  private redrawHead(): void {
    send(...this.fillHead(), ...this.noticeRecords());
  }

  /** Refills the head and updates Save, shown while the file is edited in Text (never the switch); `rebuild`: for new words. */
  private fillHead(rebuild = false): MutationRecord[] {
    const path = this.path;
    const show = path !== null && this.shown.kind === "editor" && !this.readOnly;
    const save = this.saveButton.records(show, path === null || !this.dirty.has(path), this.s.t("save"), () => this.save(), rebuild);
    const s = this.s;
    const refresh = this.refreshBox.show([path !== null, s], () =>
      path === null ? null : el("ui-icon-button", { icon: "refresh-cw", label: s.t("refreshFile"), size: "small" }, [], { press: () => void this.refresh() }),
    );
    return [...this.headMenu.update(path), ...this.head.fill(this.headNode()), ...save, ...refresh];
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
      case "editor": {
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

  private headNode(): ElementNode | null {
    const path = this.path;
    return path === null ? null : headNode(this.s, path, this.readOnly, this.dirty.has(path));
  }

  /** The Text | Rendered switch of a Markdown file shown as either; none otherwise. */
  private switchNode(): ElementNode | null {
    this.switcher = null;
    if (this.mode === null || (this.shown.kind !== "editor" && this.shown.kind !== "rendered")) return null;
    this.switcher = el("ui-segmented", { value: this.mode, label: this.s.t("modeLabel"), options: modeOptions(this.s) }, [], {
      change: ({ value }) => {
        if (isMode(value)) this.setMode(value);
      },
    });
    return this.switcher;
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
    if (this.shown.kind === "rendered") return this.dirty.has(path) ? el("ui-text", { tone: "warning" }, [this.s.t("renderedUnsaved")]) : null;
    return this.shown.kind === "editor" ? this.sync.noteNode(path) : null;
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
    return messageNode(this.s, path, b) as ElementNode;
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
      { doc: path, path, source: EDITOR_SOURCE, menu: "files.editor-selection", ...this.extensions.props() },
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

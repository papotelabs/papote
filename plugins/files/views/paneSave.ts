// Saving the file shown in the pane (filePane.ts): Save and Ctrl S, a save asked by closing its tab
// (`saveNow`), and auto save (autoSave.ts). The editor saves itself on its `save.run`; this keeps
// which file's save runs, whether it is an auto save (no "Saved" toast), and who waits to hear
// how it went.
//
// Before the editor goes (another file, Rendered, its tab closing) the pane waits for `flush`: the
// delayed auto save that still waits is carried out, and a save that runs ends, while the editor
// is in the tree. Only there can a save start (`save.run` goes to the node, which names its own
// root and file, so none goes to another file or root) and its `saved`, `conflict` or `error`
// reach the view: the unsaved mark is then true, and a refusal is said. Edits typed while a save
// ran are saved in their turn (editorEvents.ts arms their delayed save when the older revision is
// saved). The wait is capped (`FLUSH_WAIT_MS`); a save still running then goes on in the shell's
// store, its buffer kept. Closing a tab waits for the save's end instead, past that cap, and holds
// auto save while it asks (`flushed`, `asking`): what its dialog offers is then true.
//
// A save's end is not always told. The editor says nothing when the disk's change was merged and
// the buffer is then clean (the edits undone), or when the file cannot be saved (read-only, not
// loaded); and `dirty: false` is no end: it comes while a write still runs, and just before
// `saved`. So a save not heard of after `SAVE_END_MS` is given up, as saved when nothing is unsaved
// then: closing goes on (it asks when edits are left, though a write slower than that may still
// land), and the file is saved by itself again. What the editor says later of a save given up sets
// the marks, and ends nothing but a save running then. A save asked while one runs (Ctrl S twice)
// is run by the editor after it when edits are left: the first `saved` is then not the end.

import { command, type ElementNode } from "@papote/plugin/view";
import type { AutoSave, SaveAttempt } from "./autoSave.ts";

type Editor = ElementNode<"ui-code-editor">;

/** How long the editor's going waits for its save at most (the save chain may run a formatter). */
export const FLUSH_WAIT_MS = 3000;

/**
 * How long a save's end is waited for at most, then given up (the head of this file): above the
 * 15 s the plugin's host gives the handler that writes, so a write that fails by that says so first.
 */
export const SAVE_END_MS = 20_000;

/** What saving needs of the pane. */
export interface SaveHost {
  /** The file shown, and its editor while one is drawn. */
  path(): string | null;
  editor(): Editor | null;
  /** The file shown's editor in Text: a Markdown file shown Rendered (or an SVG's Preview) goes to Text first. */
  textEditor(): Editor | null;
  /** Whether the body is the editor, not read-only, with no clash with the disk to settle. */
  canAutoSave(): boolean;
  dirty(path: string): boolean;
  /** What a save of `path` the person asked for needs done first (the file written back): true once done; null when nothing. */
  before?(path: string): Promise<boolean> | null;
  /** The file shown is drawn as last saved (Rendered, an SVG's Preview): what shows it so again; null in the editor. */
  asSaved?(): (() => void) | null;
}

export class SaveRun {
  /** The file whose save runs, so an error then is the save's; any other is not. */
  path: string | null = null;
  /** The save running is an auto save. */
  auto = false;
  /** A save was asked while the one running ran: the editor runs it after that one, when edits are left. */
  private again = false;
  /** Gives the save running up when its end is not told (`SAVE_END_MS`). */
  private limit: ReturnType<typeof setTimeout> | null = null;
  private waiting: ((ok: boolean) => void)[] = [];
  /** Rises each time the pane is asked for a file or a mode (`leaving`, `stay`). */
  private asked = 0;
  /** Above 0 while closing asks about the edits of the file shown (`asking`). */
  private held = 0;
  /** Above 0 while closing waits for the save of the file shown (`flushed`). */
  private closes = 0;
  private readonly host: SaveHost;

  constructor(host: SaveHost) {
    this.host = host;
  }

  /** Sends Ctrl S's `save.run` to `editor`, the editor of `path`; its end is waited for `SAVE_END_MS` from now. */
  start(editor: Editor, path: string, auto = false): void {
    this.again = this.path === path;
    this.path = path;
    this.auto = auto;
    this.arm(path);
    const first = auto ? null : (this.host.before?.(path) ?? null);
    if (first === null) return void command(editor, "save.run");
    void first.then((ok) => {
      // Only the editor still shown takes it: a removed node takes no command.
      if (ok && this.host.editor() === editor) command(editor, "save.run");
      else if (this.path === path) this.done(false);
    });
  }

  /** The save of `path` is given up when no end of it is told in time: on disk if nothing is unsaved then. */
  private arm(path: string): void {
    if (this.limit !== null) clearTimeout(this.limit);
    this.limit = setTimeout(() => {
      this.limit = null;
      if (this.path === path) this.done(!this.host.dirty(path));
    }, SAVE_END_MS);
  }

  /**
   * The editor said `saved`; `unsaved`: its buffer holds newer edits. The end of the save running,
   * unless another was asked while it ran: the editor then saves once more when edits are left,
   * and that save is the one waited for, with its own time.
   */
  saved(unsaved: boolean): void {
    const path = this.path;
    if (path === null || !this.again || !unsaved) return this.done(true);
    this.again = false;
    this.arm(path);
  }

  /**
   * Save and Ctrl S: the file shown, when it has unsaved edits. Shown as last saved (Rendered), it
   * is saved in Text, then shown again as it was, with the text now saved; a save refused stays in
   * Text, where the clash or the error is.
   */
  save(): void {
    const [editor, path, back] = [this.host.editor(), this.host.path(), this.host.asSaved?.() ?? null];
    if (path === null || !this.host.dirty(path)) return;
    if (back !== null) void this.saveNow(path).then((ok) => { if (ok && this.host.path() === path) back(); });
    else if (editor) this.start(editor, path);
  }

  /**
   * Saves `file`, the file shown, in Text: true once on disk or when there was nothing to save,
   * false when the save was refused (changed on disk) or failed, edits typed while it ran are left
   * unsaved, there is no editor to save with, or the pane shows another file (one asked for while
   * it still waits for a save: nothing of the file shown is saved in its name).
   */
  async saveNow(file: string): Promise<boolean> {
    if (this.host.path() !== file) return false;
    const editor = this.host.textEditor();
    if (!this.host.dirty(file)) return true;
    if (!editor) return false;
    this.start(editor, file);
    return (await this.ended()) && !this.host.dirty(file);
  }

  /**
   * An auto save of `path`, if it may run now. A clash with the disk is the person's to settle.
   * None starts while closing asks about the edits (`asking`): it waits, as behind a save running.
   */
  autoSave(path: string): SaveAttempt {
    const editor = this.host.editor();
    if (!editor || this.host.path() !== path || !this.host.canAutoSave() || !this.host.dirty(path)) return "skipped";
    if (this.path === path || this.held > 0) return "busy";
    this.start(editor, path, true);
    return "started";
  }

  /**
   * While `ask` asks whether to save the edits of the file shown, nothing saves them by itself:
   * "Don't save" then drops edits that no write, started under the question, can still put on disk.
   */
  async asking<T>(ask: () => Promise<T>): Promise<T> {
    this.held += 1;
    try {
      return await ask();
    } finally {
      this.held -= 1;
    }
  }

  /** Whether the editor's going has a save to wait for (`flush`): one runs, or a delayed one waits. */
  waits(auto: AutoSave): boolean {
    return this.path !== null || auto.pending;
  }

  /**
   * The editor is asked to go (another file, or with `mode` another mode of the file shown). Null
   * when no save is to wait for: it goes at once. Else the wait (`flush`), which answers false when
   * the pane was asked something else meanwhile: the later asking wins, and this one is dropped. A
   * mode asked for while closing waits for the file's save (`flushed`) is dropped at once.
   */
  leaving(auto: AutoSave, mode = false): Promise<boolean> | null {
    if (mode && this.closes > 0) return Promise.resolve(false);
    const asked = ++this.asked;
    if (!this.waits(auto)) return null;
    return this.flush(auto).then(() => asked === this.asked);
  }

  /** The file shown is asked for again: a going that waits for its save is dropped. */
  stay(): void {
    this.asked += 1;
  }

  /**
   * Before the tab of `file`, the file shown, closes: its save that waits or runs is carried out.
   * True when the file then has no unsaved edits, so closing has nothing to ask; false when some
   * are left (no auto save, one refused or failed) or the pane shows another file. The wait is not
   * capped as `flush` is: closing asks nothing while a write still runs, since its "Don't save"
   * could not stop it. It ends with each save, which is given up when its end is not told
   * (`SAVE_END_MS`), or when the pane is asked for another file (`done`). The editor stays while
   * it waits: another mode that waits to be shown is dropped (`stay`), as is one asked for
   * meanwhile (`leaving`), or its cap would end this wait with the write still running.
   */
  async flushed(file: string, auto: AutoSave): Promise<boolean> {
    if (this.host.path() !== file) return false;
    if (!this.waits(auto)) return !this.host.dirty(file);
    this.stay();
    this.closes += 1;
    try {
      await this.drain(auto);
    } finally {
      this.closes -= 1;
    }
    return this.host.path() === file && !this.host.dirty(file);
  }

  /**
   * Ends once the save running has ended and the delayed auto save that waited was carried out
   * (the head of this file), or after `FLUSH_WAIT_MS`. A save that was refused or failed is not
   * followed by another: the delayed one is then the caller's to drop, the edits staying unsaved.
   */
  flush(auto: AutoSave): Promise<void> {
    return new Promise((resolve) => {
      const cap = setTimeout(resolve, FLUSH_WAIT_MS);
      void this.drain(auto).then(() => {
        clearTimeout(cap);
        resolve();
      });
    });
  }

  /**
   * The save running ends, then the delayed one that waits is carried out, until none is left: a
   * save that ends with newer edits in the buffer leaves theirs waiting (editorEvents.ts), which
   * takes the person typing through each save. Stops at the first save refused or failed. Several
   * may wait at once (closing a tab while Rendered waits): the delayed save is carried out by the
   * first, and the others wait for that save too, so each goes on while one runs. None then runs
   * when the delayed save was held (`asking`) or had nothing to save: the wait is over.
   */
  private async drain(auto: AutoSave): Promise<void> {
    for (;;) {
      if (this.path !== null && !(await this.ended())) return;
      auto.flush();
      if (this.path === null) return;
    }
  }

  /** How the save running ends: true once on disk. */
  private ended(): Promise<boolean> {
    return new Promise((resolve) => this.waiting.push(resolve));
  }

  /** The save ended (`ok`), or was given up: tells those waiting. Its time limit goes with it. */
  done(ok: boolean): void {
    if (this.limit !== null) clearTimeout(this.limit);
    this.limit = null;
    this.path = null;
    this.auto = false;
    this.again = false;
    const waiting = this.waiting;
    this.waiting = [];
    for (const tell of waiting) tell(ok);
  }
}

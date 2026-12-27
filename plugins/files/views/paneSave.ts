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
// store, its buffer kept. Closing a tab waits without a cap and holds auto save while it asks
// (`flushed`, `asking`): what its dialog offers is then true.

import { command, type ElementNode } from "@papote/plugin/view";
import type { AutoSave, SaveAttempt } from "./autoSave.ts";

type Editor = ElementNode<"ui-code-editor">;

/** How long the editor's going waits for its save at most (the save chain may run a formatter). */
export const FLUSH_WAIT_MS = 3000;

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
}

export class SaveRun {
  /** The file whose save runs, so an error then is the save's; any other is not. */
  path: string | null = null;
  /** The save running is an auto save. */
  auto = false;
  private waiting: ((ok: boolean) => void)[] = [];
  /** Rises each time the pane is asked for a file or a mode (`leaving`, `stay`). */
  private asked = 0;
  /** Above 0 while closing asks about the edits of the file shown (`asking`). */
  private held = 0;
  private readonly host: SaveHost;

  constructor(host: SaveHost) {
    this.host = host;
  }

  /** Sends Ctrl S's `save.run` to `editor`, the editor of `path`. */
  start(editor: Editor, path: string, auto = false): void {
    this.path = path;
    this.auto = auto;
    command(editor, "save.run");
  }

  /** Save: the file shown, when it has unsaved edits. */
  save(): void {
    const [editor, path] = [this.host.editor(), this.host.path()];
    if (editor && path !== null && this.host.dirty(path)) this.start(editor, path);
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
   * The editor is asked to go (another file, another mode). Null when no save is to wait for: it
   * goes at once. Else the wait (`flush`), which answers false when the pane was asked something
   * else meanwhile: the later asking wins, and this one is dropped.
   */
  leaving(auto: AutoSave): Promise<boolean> | null {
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
   * are left (no auto save, one refused or failed) or the pane shows another file. The wait has no
   * cap here, unlike `flush`: closing asks nothing while a write still runs, since its "Don't save"
   * could not stop it. It ends with the save, which the plugin's host times out, or when the pane
   * is asked for another file (`done`).
   */
  async flushed(file: string, auto: AutoSave): Promise<boolean> {
    if (this.host.path() !== file) return false;
    if (this.waits(auto)) await this.drain(auto);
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
   * takes the person typing through each save. Stops at the first save refused or failed.
   */
  private async drain(auto: AutoSave): Promise<void> {
    for (;;) {
      if (this.path !== null && !(await this.ended())) return;
      if (auto.flush() !== "started") return;
    }
  }

  /** How the save running ends: true once on disk. */
  private ended(): Promise<boolean> {
    return new Promise((resolve) => this.waiting.push(resolve));
  }

  /** The save ended (`ok`), or was given up: tells those waiting. */
  done(ok: boolean): void {
    this.path = null;
    this.auto = false;
    const waiting = this.waiting;
    this.waiting = [];
    for (const tell of waiting) tell(ok);
  }
}

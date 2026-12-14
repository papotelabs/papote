// Saving the file shown in the pane (filePane.ts): Save and Ctrl S, a save asked by closing its tab
// (`saveNow`), and auto save (autoSave.ts). The editor saves itself on its `save.run`; this keeps
// which file's save runs, whether it is an auto save (no "Saved" toast), and who waits to hear
// how it went.

import { command, type ElementNode } from "@papote/plugin/view";
import type { SaveAttempt } from "./autoSave.ts";

type Editor = ElementNode<"ui-code-editor">;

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
   * Saves the file shown, in Text: true once on disk or when there was nothing to save, false when
   * the save was refused (changed on disk) or failed, or there is no editor to save with.
   */
  saveNow(): Promise<boolean> {
    const editor = this.host.textEditor();
    const path = this.host.path();
    if (path === null || !this.host.dirty(path)) return Promise.resolve(true);
    if (!editor) return Promise.resolve(false);
    this.start(editor, path);
    return new Promise((resolve) => this.waiting.push(resolve));
  }

  /** An auto save of `path`, if it may run now. A clash with the disk is the person's to settle. */
  autoSave(path: string): SaveAttempt {
    const editor = this.host.editor();
    if (!editor || this.host.path() !== path || !this.host.canAutoSave() || !this.host.dirty(path)) return "skipped";
    if (this.path === path) return "busy";
    this.start(editor, path, true);
    return "started";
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

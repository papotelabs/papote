// Edits to other files from a rename or a code action (the code editor's `edits` event; wiki: Code
// editor widget, "Extension points"). The editor already put the shown file's own edits in its
// buffer. Here, for each other file:
//
// - the file shown, clean: its editor gets the `apply` command (one undo step, base = the version
//   it holds), which leaves the edit unsaved, as typing would;
// - a file with unsaved edits in a tab: not touched (its buffer is the shell's, and only the editor
//   shown can be sent a command): said in the toast, for the person to open it and try again;
// - any other file: written on disk by the backend's `editor.applyEdits`, after its text was read
//   (the toast's Undo needs it).
//
// The toast says what was done ("Renamed to "x" in 3 files", or the action's title) and what failed;
// when every file was written by this call, **Undo** writes the inverse edits through the same path,
// guarded by the versions just written. Files put in an editor are undone with the editor's own Undo.

import { toast, type ElementNode } from "@papote/plugin/view";
import type { FileEdit, TextChange } from "@papote/plugin";
import { nameOf } from "./address.ts";
import { inverseOf, textChangesOf, type EditsEvent } from "./editsModel.ts";
import type { Strings } from "./strings.ts";
import { isObject, reason } from "./util.ts";

/** What the run needs from the Files tab. */
export interface EditsHost {
  strings(): Strings;
  /** The editor of `path`, when it is the file shown in Text; null otherwise. */
  editorOf(path: string): ElementNode<"ui-code-editor"> | null;
  /** Whether `path` has unsaved edits in a tab. */
  dirty(path: string): boolean;
  /** The version the editor of `path` holds as its base, if known. */
  baseOf(path: string): string | null;
  /** The text of `path` as saved. */
  read(path: string): Promise<string>;
  /** The backend's `editor.applyEdits`. */
  applyEdits(edits: FileEdit[], versions?: Record<string, string>): Promise<unknown>;
  /** Sends the editor the `apply` command. */
  apply(editor: ElementNode<"ui-code-editor">, base: string, changes: TextChange[], label: string): void;
}

/** One file that could not be changed, and why. */
export interface EditFailure {
  path: string;
  message: string;
}

/** What one run did. */
export interface EditsOutcome {
  /** Files put in the editor shown. */
  applied: string[];
  /** Files written on disk, with their new versions. */
  written: { path: string; version: string }[];
  failed: EditFailure[];
  /** The edits that put the written files back; null when the toast offers no Undo. */
  undo: { edits: FileEdit[]; versions: Record<string, string> } | null;
}

/** `editor.applyEdits`' answer, read. */
function readApplied(answer: unknown): { written: { path: string; version: string }[]; failed: EditFailure[] } | null {
  if (!isObject(answer) || !Array.isArray(answer.written) || !Array.isArray(answer.failed)) return null;
  const written: { path: string; version: string }[] = [];
  for (const w of answer.written as unknown[]) {
    if (!isObject(w) || typeof w.path !== "string" || typeof w.version !== "string") return null;
    written.push({ path: w.path, version: w.version });
  }
  const failed: EditFailure[] = [];
  for (const f of answer.failed as unknown[]) {
    if (!isObject(f) || typeof f.path !== "string") return null;
    failed.push({ path: f.path, message: typeof f.message === "string" ? f.message : String(f.code ?? "") });
  }
  return { written, failed };
}

export class EditsRun {
  private readonly host: EditsHost;

  constructor(host: EditsHost) {
    this.host = host;
  }

  /** Puts the event's edits in the other files, then says what was done. */
  async handle(event: EditsEvent): Promise<EditsOutcome> {
    const { host } = this;
    const s = host.strings();
    const applied: string[] = [];
    const failed: EditFailure[] = [];
    const disk: FileEdit[] = [];
    const originals = new Map<string, string>();
    for (const edit of event.edits) {
      const editor = host.editorOf(edit.path);
      if (host.dirty(edit.path)) {
        failed.push({ path: edit.path, message: s.t("editsUnsaved") });
        continue;
      }
      try {
        const text = await host.read(edit.path);
        if (editor) {
          const base = host.baseOf(edit.path);
          const changes = textChangesOf(text, edit);
          if (base === null || !changes) throw new Error(s.t("editsNoFit"));
          host.apply(editor, base, changes, event.label);
          applied.push(edit.path);
        } else {
          originals.set(edit.path, text);
          disk.push(edit);
        }
      } catch (error) {
        failed.push({ path: edit.path, message: reason(error) });
      }
    }
    let written: EditsOutcome["written"] = [];
    if (disk.length > 0) {
      try {
        const answer = readApplied(await host.applyEdits(disk));
        if (!answer) throw new Error(s.t("editsBadAnswer"));
        written = answer.written;
        failed.push(...answer.failed);
      } catch (error) {
        for (const e of disk) failed.push({ path: e.path, message: reason(error) });
      }
    }
    const undo = this.undoOf(event, written, applied, failed, originals);
    this.say(event, { applied, written, failed, undo });
    return { applied, written, failed, undo };
  }

  /** The edits that put the written files back, when every file was written by the run and the texts are known. */
  private undoOf(event: EditsEvent, written: EditsOutcome["written"], applied: string[], failed: EditFailure[], originals: Map<string, string>): EditsOutcome["undo"] {
    if (failed.length > 0 || applied.length > 0 || written.length === 0) return null;
    const edits: FileEdit[] = [];
    const versions: Record<string, string> = {};
    for (const w of written) {
      const edit = event.edits.find((e) => e.path === w.path);
      const original = originals.get(w.path);
      const inverse = edit && original !== undefined ? inverseOf(original, edit) : null;
      if (!inverse) return null;
      edits.push(inverse);
      versions[w.path] = w.version;
    }
    return { edits, versions };
  }

  private say(event: EditsEvent, outcome: EditsOutcome): void {
    const s = this.host.strings();
    const count = outcome.applied.length + outcome.written.length + (event.here ? 1 : 0);
    const parts = [count > 0 ? s.plural("editsDone", count, { label: event.label }) : s.t("editsNone", { label: event.label })];
    if (outcome.failed.length > 0) parts.push(s.t("editsFailed", { list: outcome.failed.map((f) => `${nameOf(f.path)}: ${f.message}`).join("; ") }));
    if (event.partial) parts.push(s.t("editsPartial"));
    const undo = outcome.undo;
    toast(parts.join(" "), {
      id: "files-edits",
      ...(outcome.failed.length > 0 || event.partial ? { tone: "warning" as const } : {}),
      ...(undo ? { action: { label: s.t("undo"), run: () => void this.undo(undo) } } : {}),
    });
  }

  /** The toast's Undo: the inverse edits, written the same way, guarded by the versions this run wrote. */
  private async undo(undo: NonNullable<EditsOutcome["undo"]>): Promise<void> {
    const s = this.host.strings();
    try {
      const answer = readApplied(await this.host.applyEdits(undo.edits, undo.versions));
      if (!answer) throw new Error(s.t("editsBadAnswer"));
      if (answer.failed.length > 0) {
        toast(s.t("editsUndoFailed", { list: answer.failed.map((f) => `${nameOf(f.path)}: ${f.message}`).join("; ") }), { id: "files-edits", tone: "warning" });
        return;
      }
      toast(s.plural("editsUndone", answer.written.length), { id: "files-edits", timeoutMs: 3000 });
    } catch (error) {
      toast(s.t("editsUndoFailed", { list: reason(error) }), { id: "files-edits", tone: "warning" });
    }
  }
}

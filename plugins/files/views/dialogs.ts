// The Files tab's dialogs: one asks for a path (New file, New folder, Rename or move), the other
// asks what to do with unsaved edits before a tab
// closes (Save, Don't save, Cancel). Each is one `ui-dialog` node made once and placed in
// the page; opening it sets its props. A failure of the action stays in the dialog, in words, so
// the person can correct the path.

import { el, send, setProp, setText, text, type ElementNode } from "@papote/plugin/view";
import { reason } from "./util.ts";

/** Which action a path dialog is for. */
export type PathKind = "new-file" | "new-folder" | "rename";

/** What opens a path dialog again with what was typed: its action, its root (root.ts), the entry renamed. */
export interface PathWhat {
  kind: PathKind;
  root: string;
  /** The path renamed or moved; `""` for New file and New folder. */
  subject: string;
}

/** A path dialog left open, as the view's kept state holds it (views/kept.ts). */
export interface PathDraft extends PathWhat {
  value: string;
}

/** The longest path a draft keeps. */
const DRAFT_CHARS = 2000;

/** A draft as kept, or undefined for anything else. */
export function readPathDraft(v: unknown): PathDraft | undefined {
  const d = v as Partial<PathDraft> | null;
  if (typeof d !== "object" || d === null || (d.kind !== "new-file" && d.kind !== "new-folder" && d.kind !== "rename")) return undefined;
  if (typeof d.root !== "string" || typeof d.subject !== "string" || typeof d.value !== "string" || d.value.length > DRAFT_CHARS) return undefined;
  if (d.kind === "rename" && d.subject === "") return undefined;
  return { kind: d.kind, root: d.root, subject: d.subject, value: d.value };
}

/** Where a path dialog keeps its draft: written as typed, cleared when it closes. */
export interface PathDraftStore {
  set(draft: PathDraft): void;
  clear(): void;
}

/** What a path dialog shows and does. */
export interface PathAsk {
  title: string;
  label: string;
  value: string;
  confirm: string;
  /** Runs the action; a throw is shown in the dialog, which stays open. */
  run: (value: string) => Promise<void>;
  /** What brings the dialog back, typed text and all, after the view's restart (none: nothing kept). */
  what?: PathWhat;
}

export class PathDialog {
  readonly node: ElementNode<"ui-form-dialog">;
  private readonly field: ElementNode<"ui-text-field">;
  private ask: PathAsk | null = null;
  private value = "";
  private busy = false;
  private readonly drafts: PathDraftStore | null;

  constructor(cancel: string, drafts?: PathDraftStore) {
    this.drafts = drafts ?? null;
    // Enter in the field is the form's submit: the field itself listens only to its input.
    this.field = el("ui-text-field", { label: "" }, [], {
      input: ({ value }) => {
        this.value = value;
        this.keep();
      },
    });
    this.node = el(
      "ui-form-dialog",
      { open: false, title: "", size: "small", submitLabel: "", cancelLabel: cancel },
      [this.field],
      { submit: () => void this.submit(this.value), close: () => this.close() },
    );
  }

  open(ask: PathAsk): void {
    this.ask = ask;
    this.value = ask.value;
    send(
      setProp(this.node, "title", ask.title),
      setProp(this.field, "label", ask.label),
      setProp(this.field, "value", ask.value),
      setProp(this.node, "submitLabel", ask.confirm),
      setProp(this.node, "error", null),
      setProp(this.node, "open", true),
    );
    this.keep();
  }

  /** The dialog and its text are a draft while it is open. */
  private keep(): void {
    const what = this.ask?.what;
    if (what !== undefined) this.drafts?.set({ ...what, value: this.value });
  }

  relabel(cancel: string): void {
    send(setProp(this.node, "cancelLabel", cancel));
  }

  /** Closes the dialog when open, its action never run (the tab shows another root). */
  cancel(): void {
    if (this.ask !== null) this.close();
  }

  private async submit(value: string): Promise<void> {
    const ask = this.ask;
    if (!ask || this.busy) return;
    this.busy = true;
    try {
      await ask.run(value.trim());
      if (this.ask === ask) this.close();
    } catch (error) {
      if (this.ask === ask) send(setProp(this.node, "error", reason(error)));
    } finally {
      this.busy = false;
    }
  }

  private close(): void {
    send(setProp(this.node, "open", false));
    this.closed();
  }

  /** Done, cancelled or closed: its draft goes at once. */
  private closed(): void {
    if (this.ask?.what !== undefined) this.drafts?.clear();
    this.ask = null;
  }
}

/** What the person chose about unsaved edits. */
export type SaveChoice = "save" | "discard" | "cancel";

/** The words of the Save-changes dialog. */
export interface SaveWords {
  title: (name: string) => string;
  body: string;
  save: string;
  discard: string;
  cancel: string;
}

/**
 * "Save changes to <name>?" before a tab with unsaved edits closes: Save, Don't save (drawn as
 * danger: the edits are lost), Cancel. Escape or a click outside is Cancel.
 */
export class SaveDialog {
  readonly node: ElementNode<"ui-dialog">;
  private readonly body = text("");
  private readonly saveWord = text("");
  private readonly discardWord = text("");
  private readonly cancelWord = text("");
  private answer: ((choice: SaveChoice) => void) | null = null;
  private readonly words: () => SaveWords;

  constructor(words: () => SaveWords) {
    this.words = words;
    const pick = (choice: SaveChoice) => () => {
      send(setProp(this.node, "open", false));
      this.settle(choice);
    };
    this.node = el(
      "ui-dialog",
      { open: false, title: "", size: "small" },
      [
        el("ui-stack", { gap: 2 }, [
          el("ui-text", {}, [this.body]),
          el("ui-row", { gap: 2, align: "end" }, [
            el("ui-button", { emphasis: "low" }, [this.cancelWord], { press: pick("cancel") }),
            el("ui-button", { tone: "danger", emphasis: "low" }, [this.discardWord], { press: pick("discard") }),
            el("ui-button", { tone: "primary" }, [this.saveWord], { press: pick("save") }),
          ]),
        ]),
      ],
      { close: () => this.settle("cancel") },
    );
  }

  /** Opens the dialog for the file `name`; answers the choice. A dialog still open is cancelled. */
  ask(name: string): Promise<SaveChoice> {
    this.settle("cancel");
    const w = this.words();
    send(
      setProp(this.node, "title", w.title(name)),
      setText(this.body, w.body),
      setText(this.saveWord, w.save),
      setText(this.discardWord, w.discard),
      setText(this.cancelWord, w.cancel),
      setProp(this.node, "open", true),
    );
    return new Promise((resolve) => (this.answer = resolve));
  }

  /** Closes the dialog when open, answering Cancel (the tab shows another root). */
  cancel(): void {
    if (this.answer === null) return;
    send(setProp(this.node, "open", false));
    this.settle("cancel");
  }

  private settle(choice: SaveChoice): void {
    const answer = this.answer;
    this.answer = null;
    answer?.(choice);
  }
}

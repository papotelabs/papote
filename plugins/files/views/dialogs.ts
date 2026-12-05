// The Files tab's dialogs: one asks for a path (New file, New folder, Rename or move), the other
// asks what to do with unsaved edits before a tab
// closes (Save, Don't save, Cancel). Each is one `ui-dialog` node made once and placed in
// the page; opening it sets its props. A failure of the action stays in the dialog, in words, so
// the person can correct the path.

import { el, send, setProp, setText, text, type ElementNode } from "@papote/plugin/view";
import { reason } from "./util.ts";

/** What a path dialog shows and does. */
export interface PathAsk {
  title: string;
  label: string;
  value: string;
  confirm: string;
  /** Runs the action; a throw is shown in the dialog, which stays open. */
  run: (value: string) => Promise<void>;
}

export class PathDialog {
  readonly node: ElementNode<"ui-dialog">;
  private readonly field: ElementNode<"ui-text-field">;
  private readonly problem = text("");
  private readonly confirmWord = text("");
  private readonly cancelWord: ReturnType<typeof text>;
  private ask: PathAsk | null = null;
  private value = "";
  private busy = false;

  constructor(cancel: string) {
    this.cancelWord = text(cancel);
    this.field = el("ui-text-field", { label: "" }, [], {
      input: ({ value }) => {
        this.value = value;
      },
      submit: ({ value }) => void this.submit(value),
    });
    this.node = el(
      "ui-dialog",
      { open: false, title: "", size: "small" },
      [
        el("ui-stack", { gap: 2 }, [
          this.field,
          el("ui-text", { tone: "danger" }, [this.problem]),
          el("ui-row", { gap: 2, align: "end" }, [
            el("ui-button", { emphasis: "low" }, [this.cancelWord], { press: () => this.close() }),
            el("ui-button", { tone: "primary" }, [this.confirmWord], { press: () => void this.submit(this.value) }),
          ]),
        ]),
      ],
      { close: () => this.closed() },
    );
  }

  open(ask: PathAsk): void {
    this.ask = ask;
    this.value = ask.value;
    send(
      setProp(this.node, "title", ask.title),
      setProp(this.field, "label", ask.label),
      setProp(this.field, "value", ask.value),
      setText(this.confirmWord, ask.confirm),
      setText(this.problem, ""),
      setProp(this.node, "open", true),
    );
  }

  relabel(cancel: string): void {
    send(setText(this.cancelWord, cancel));
  }

  private async submit(value: string): Promise<void> {
    const ask = this.ask;
    if (!ask || this.busy) return;
    this.busy = true;
    try {
      await ask.run(value.trim());
      this.close();
    } catch (error) {
      send(setText(this.problem, reason(error)));
    } finally {
      this.busy = false;
    }
  }

  private close(): void {
    send(setProp(this.node, "open", false));
    this.closed();
  }

  private closed(): void {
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

  private settle(choice: SaveChoice): void {
    const answer = this.answer;
    this.answer = null;
    answer?.(choice);
  }
}

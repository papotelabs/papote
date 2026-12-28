// The parts of a form that change after it is drawn, each in a place of its own: the message
// above the buttons (the backend's refusal, told inline), the Save button, disabled while the
// backend answers, and the error of a required field left empty. The fields belong to the shell,
// so the form is built once and never redrawn.
//
// The form is a column: its page header, its fields in a `ui-scroll`, then the footer made here
// (a divider, the message, Cancel and Save), which does not scroll. A form that replaces another
// when the layout changes takes what that one says: its message and its fields' errors.

import { el, insert, remove, send, setProp, setText, text, type ElementNode, type WireText } from "@papote/plugin/view";

/** The texts of the Save button: at rest, and while the backend answers. */
export interface SaveLabels {
  save: string;
  saving: string;
}

/** Why the form was not saved, above the buttons. */
function messageOf(error: string): ElementNode {
  return el("ui-stack", { padInline: 3, padBlock: 2 }, [el("ui-panel", { tone: "danger" }, [el("ui-text", { size: "small" }, [error])])]);
}

export class SaveFeedback {
  /** Where the message goes, above the buttons. A row: it keeps its height in the column, where a stack would take a share of the room left. */
  readonly messageHost: ElementNode;
  readonly saveButton: ElementNode<"ui-button">;
  private readonly saveLabel: WireText;
  private readonly labels: SaveLabels;
  /** What is said above the buttons, and its node. */
  private said: string | null;
  private message: ElementNode | null;

  /** `press`: what Save does. `shown`: a message to start with, drawn from the start. */
  constructor(labels: SaveLabels, press: () => void, shown: string | null = null) {
    this.labels = labels;
    this.saveLabel = text(labels.save);
    this.saveButton = el("ui-button", { tone: "primary", icon: "save" }, [this.saveLabel], { press });
    this.said = shown;
    this.message = shown === null ? null : messageOf(shown);
    this.messageHost = el("ui-row", {}, this.message ? [this.message] : []);
  }

  /** The message shown now, null when there is none. */
  get shown(): string | null {
    return this.said;
  }

  /** The form's footer, after its `ui-scroll`: a divider, the message's place, then the row of Cancel and Save. */
  footer(cancelLabel: string, cancel: () => void): ElementNode[] {
    return [
      el("ui-divider"),
      this.messageHost,
      el("ui-row", { gap: 2, justify: "end", padInline: 3, padBlock: 2 }, [el("ui-button", { emphasis: "low" }, [cancelLabel], { press: cancel }), this.saveButton]),
    ];
  }

  /** Shows `error` (or nothing) above the buttons. */
  showError(error: string | null): void {
    const records = [];
    if (this.message) records.push(remove(this.messageHost, 0));
    this.said = error;
    this.message = error === null ? null : messageOf(error);
    if (this.message) records.push(insert(this.messageHost, 0, this.message));
    if (records.length > 0) send(...records);
  }

  /** Save is pressed and waits for the backend, or is free again. */
  setSaving(saving: boolean): void {
    send(setProp(this.saveButton, "disabled", saving), setText(this.saveLabel, saving ? this.labels.saving : this.labels.save));
  }
}

/** The fields a form cannot be saved without: each says, at the field, that it is empty. */
export class RequiredFields<K extends string> {
  private readonly messages: Record<K, string>;
  private readonly keys: readonly K[];
  /** The fields that say they are empty. */
  private readonly missing: Set<K>;
  /** The fields' nodes, each once drawn. */
  private readonly nodes = new Map<K, ElementNode<"ui-text-field">>();

  /** `messages`: what each field says when empty. `from`: the fields of the form this one replaces, which say they are empty here too. */
  constructor(messages: Record<K, string>, from?: RequiredFields<K>) {
    this.messages = messages;
    this.keys = Object.keys(messages) as K[];
    this.missing = new Set(from?.missing);
  }

  /** The props to spread in the field when it is drawn: its error while it says it is empty. */
  props(key: K): { error?: string } {
    return this.missing.has(key) ? { error: this.messages[key] } : {};
  }

  /** Remembers the field's node, and returns it. */
  bind(key: K, node: ElementNode<"ui-text-field">): ElementNode<"ui-text-field"> {
    this.nodes.set(key, node);
    return node;
  }

  /** Says at each field left empty that it is, and nothing at the others, in one batch of what changed. True when none is empty. */
  check(values: Record<K, string>): boolean {
    const records = [];
    for (const key of this.keys) {
      const empty = values[key].trim() === "";
      if (empty === this.missing.has(key)) continue;
      if (empty) this.missing.add(key);
      else this.missing.delete(key);
      const node = this.nodes.get(key);
      if (node) records.push(setProp(node, "error", empty ? this.messages[key] : null));
    }
    if (records.length > 0) send(...records);
    return this.missing.size === 0;
  }

  /** A field was typed in: it no longer says it is empty once it holds something. */
  typed(key: K, value: string): void {
    if (value.trim() === "" || !this.missing.delete(key)) return;
    const node = this.nodes.get(key);
    if (node) send(setProp(node, "error", null));
  }
}

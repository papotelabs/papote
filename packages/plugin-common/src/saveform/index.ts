// The two parts of a form that change after it is drawn, each in a place of its own: the message
// above the buttons (the backend's refusal, told inline) and the Save button, disabled while the
// backend answers. The fields belong to the shell, so the form is built once and never redrawn.

import { el, insert, remove, send, setProp, setText, text, type ElementNode, type WireText } from "@papote/plugin/view";

/** The texts of the Save button: at rest, and while the backend answers. */
export interface SaveLabels {
  save: string;
  saving: string;
}

export class SaveFeedback {
  /** Where the message goes: drawn above the buttons. */
  readonly messageHost: ElementNode = el("ui-stack", { gap: 0 }, []);
  readonly saveButton: ElementNode<"ui-button">;
  private readonly saveLabel: WireText;
  private readonly labels: SaveLabels;
  private message: ElementNode | null = null;

  /** `press`: what Save does. */
  constructor(labels: SaveLabels, press: () => void) {
    this.labels = labels;
    this.saveLabel = text(labels.save);
    this.saveButton = el("ui-button", { tone: "primary", icon: "save" }, [this.saveLabel], { press });
  }

  /** The message's place, then the row of Cancel and Save: the form's last children. */
  footer(cancelLabel: string, cancel: () => void): ElementNode[] {
    return [this.messageHost, el("ui-row", { gap: 2, justify: "end" }, [el("ui-button", { emphasis: "low" }, [cancelLabel], { press: cancel }), this.saveButton])];
  }

  /** Shows `error` (or nothing) above the buttons. */
  showError(error: string | null): void {
    const records = [];
    if (this.message) records.push(remove(this.messageHost, 0));
    this.message = error === null ? null : el("ui-panel", { tone: "danger" }, [el("ui-text", { size: "small" }, [error])]);
    if (this.message) records.push(insert(this.messageHost, 0, this.message));
    if (records.length > 0) send(...records);
  }

  /** Save is pressed and waits for the backend, or is free again. */
  setSaving(saving: boolean): void {
    send(setProp(this.saveButton, "disabled", saving), setText(this.saveLabel, saving ? this.labels.saving : this.labels.save));
  }
}

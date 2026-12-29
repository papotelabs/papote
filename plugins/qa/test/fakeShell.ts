// A stand-in for the shell, to run the QA view in a test: the common FakeShell
// (@papote/plugin-common/testing), which answers `call`s with the test's handlers, with how the
// view is `init`ed and the toasts it shows.

import { FakeShell as CommonFakeShell, type Message, type Node } from "@papote/plugin-common/testing";

export type { Handler, Node } from "@papote/plugin-common/testing";

/** A toast as a view sends it. */
export interface Toast {
  t: "toast";
  id: string;
  text: string;
  tone?: string;
  action?: { label: string };
}

/** An error the shell answers a view's ask with (`CallError.code`, `.message`, `.data`). */
export interface AskError {
  code: string | number;
  message: string;
  data?: Record<string, unknown>;
}

export class FakeShell extends CommonFakeShell {
  /** Answers each `startConversations` (by its place, from 0, and what it asks) with an error, or null to let it start; none: every one starts. */
  startError: ((nth: number, conversations: { agent: string; task: string; title?: string }[]) => AskError | null) | null = null;
  /** Answers each approve, run or revoke of an automation with an error; null: it is done. */
  automationError: AskError | null = null;

  /** What approve, run or revoke answer instead of the common fake's (a run that did not start: `{ state, started: false }`). */
  automationValue: ((message: Message) => unknown) | null = null;

  protected override onMessage(message: Message): boolean {
    if (message.t === "automation" && this.automationError === null && this.automationValue) {
      this.post({ t: "result", id: message.id, ok: true, value: this.automationValue(message) });
      return true;
    }
    let error: AskError | null = null;
    if (message.t === "start" && this.startError) {
      const nth = this.sent("start").length - 1;
      error = this.startError(nth, message.conversations as { agent: string; task: string; title?: string }[]);
    } else if (message.t === "automation") {
      error = this.automationError;
    }
    if (error === null) return false;
    this.post({ t: "result", id: message.id, ok: false, error });
    return true;
  }

  /** The conversations of the `n`th `startConversations` the view made (the last by default). */
  starts(n = -1): { agent: string; task: string; title?: string }[] {
    return (this.sent("start").at(n)?.conversations ?? []) as { agent: string; task: string; title?: string }[];
  }

  init(slot: string, context: Record<string, unknown>, size = "regular", locale = "en"): void {
    this.initView(slot, context, size, locale);
  }

  /** The toasts the view sent, in order. */
  toasts(): Toast[] {
    return this.sent("toast") as unknown as Toast[];
  }

  /** The texts of the toasts in `tone` (every toast when left out), in order. */
  told(tone?: string): string[] {
    return this.toasts().filter((t) => tone === undefined || t.tone === tone).map((t) => t.text);
  }

  /** The person presses the button of the toast `id` (its Retry). */
  pressToast(id: string): void {
    this.post({ t: "toast-action", id });
  }

  /** A failure drawn in the layout, which the views never do: red text, an error state, a danger banner, a dialog's error line. */
  reds(): Node[] {
    return [
      ...this.all("ui-text", { tone: "danger" }),
      ...this.all("ui-error-state"),
      ...this.all("ui-callout", { tone: "danger" }),
      ...this.all("ui-form-dialog").filter((n) => n.props.error !== undefined && n.props.error !== null),
    ];
  }
}

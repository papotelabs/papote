// A stand-in for the shell, to run a Calendar view in a test: the common FakeShell
// (@papote/plugin-common/testing), which answers `call`s with the test's handlers, with how the
// views are `init`ed, the addresses they navigate to and the toasts they show.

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

export class FakeShell extends CommonFakeShell {
  /** The shell installed last: the view of the test running talks to it. */
  static installed: FakeShell | null = null;
  /** Each `navigate` the view sent: its `route`, or its `query` as JSON, in order. */
  readonly navigations: string[] = [];

  override install(): void {
    super.install();
    FakeShell.installed = this;
  }

  init(slot: string, context: Record<string, unknown>, size = "regular", locale = "en"): void {
    this.initView(slot, context, size, locale);
  }

  context(context: Record<string, unknown>): void {
    this.sendContext(context);
  }

  /** The shell resends `init` with another size class or locale: the view hears what changed. */
  environment(slot: string, context: Record<string, unknown>, size: string, locale: string): void {
    this.initView(slot, context, size, locale);
  }

  /** The view is shown again, or hidden. */
  visibility(visible: boolean): void {
    this.post({ t: visible ? "visible" : "hidden" });
  }

  /** The toasts the view sent, in order: a failure is in the danger tone, a start neutral; one with the `id` of an earlier one replaces it on screen. */
  toasts(): Toast[] {
    return this.sent("toast") as unknown as Toast[];
  }

  /** The texts of the toasts in `tone` (every toast when left out), in order. */
  told(tone?: string): string[] {
    return this.toasts().filter((t) => tone === undefined || t.tone === tone).map((t) => t.text);
  }

  /** The person presses the button of the toast `id` (its Retry), as the shell's `toast-action`. */
  pressToast(id: string): void {
    this.post({ t: "toast-action", id });
  }

  /** The rows of the events' tables: each one's event title, the first `ui-text` in it. */
  titles(): string[] {
    return this.all("ui-table-row").map((r) => this.textOf([...this.walk(r.id)].find((n) => n.tag === "ui-text") as Node));
  }

  /** The table row of the event titled `title`, its text with Intl's thin spaces as plain ones. */
  rowText(title: string): string {
    const row = this.all("ui-table-row").find((r) => [...this.walk(r.id)].some((n) => n.tag === "ui-text" && this.textOf(n) === title));
    return row ? this.text(row).replace(/\s/gu, " ") : "";
  }

  /** A failure drawn in the layout, which the views never do: red text, an error state, a danger banner (a form's errors are its fields' and its own). */
  reds(): Node[] {
    return [...this.all("ui-text", { tone: "danger" }), ...this.all("ui-callout", { tone: "danger" })];
  }

  /** The errors shown under the form's fields, by label. */
  fieldErrors(): Record<string, unknown> {
    return Object.fromEntries([...this.walk()].filter((n) => typeof n.props.error === "string" && n.tag !== "ui-form-dialog").map((n) => [n.props.label, n.props.error]));
  }

  protected override onMessage(m: Message): boolean {
    if (m.t === "navigate") {
      this.navigations.push(typeof m.route === "string" ? m.route : JSON.stringify(m.query ?? {}));
      return true;
    }
    return false;
  }
}

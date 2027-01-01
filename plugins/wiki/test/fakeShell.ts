// A stand-in for the shell, to run the Wiki tab (views/tab.ts) and the Pages pane (views/pages.ts)
// in a test: the common FakeShell (@papote/plugin-common/testing) with how those two views are
// `init`ed and given their context.

import { FakeShell as CommonFakeShell, type Node } from "@papote/plugin-common/testing";
import { afterEach, vi } from "vitest";

export type { Handler, Message, Node } from "@papote/plugin-common/testing";

/** A toast as a view sends it. */
export interface Toast {
  t: "toast";
  id: string;
  text: string;
  tone?: string;
  action?: { label: string };
}

export class FakeShell extends CommonFakeShell {
  /** The shell installed last: its view runs until the test ends (below). */
  static last: FakeShell | null = null;

  override install(): void {
    FakeShell.last = this;
    super.install();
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

  /** A failure drawn in the layout, which the views never do: red text, an error state, a danger banner (a dialog's own error is not one). */
  reds(): Node[] {
    return [...this.all("ui-text", { tone: "danger" }), ...this.all("ui-callout", { tone: "danger" })];
  }

  /** The error under the field labelled `label`, if any. */
  fieldError(label: string): unknown {
    const field = [...this.all("ui-text-field", { label }), ...this.all("ui-text-area", { label }), ...this.all("ui-combobox", { label })];
    if (field.length !== 1) throw new Error(`${field.length} fields are labelled ${label}`);
    return field[0]?.props.error;
  }

  init(path: string[] = [], size = "wide", query: Record<string, string> = {}): void {
    this.initView("shell.tab", { tab: "wiki", path, query }, size);
  }

  /** `init` of a pane of the Wiki tab, the work area at `path`. */
  initPane(path: string[] = [], size = "compact"): void {
    this.initView("shell.pane", { pane: "pages", tab: "wiki", route: { tab: "wiki", path, query: {} } }, size);
  }

  context(path: string[], query: Record<string, string> = {}): void {
    this.sendContext({ tab: "wiki", path, query });
  }

  paneContext(path: string[]): void {
    this.sendContext({ pane: "pages", tab: "wiki", route: { tab: "wiki", path, query: {} } });
  }
}

// Each test's view ends with the test, as the shell ends a worker, while its shell is still the
// worker scope. Left running, its late writes (a typed draft's, 300 ms on) would reach the next
// test's shell, whose answers, numbered from 1 as that view's calls are, would answer one of them.
afterEach(async () => {
  const last = FakeShell.last;
  FakeShell.last = null;
  if (last === null) return;
  // A test on fake timers is over: the dispose goes by the real ones.
  if (vi.isFakeTimers()) vi.useRealTimers();
  last.post({ t: "dispose" });
  await last.settle();
});

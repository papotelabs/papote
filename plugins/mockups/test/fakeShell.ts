// A stand-in for the shell, to run the Mockups tab (views/tab.ts) in a test: the common FakeShell
// (@papote/plugin-common/testing), with how the tab is `init`ed and given its address. `settle`
// does not wait for a call a test holds, so overlapping loads can be ordered by hand.

import { FakeShell as CommonFakeShell, type Node } from "@papote/plugin-common/testing";
import { afterEach, vi } from "vitest";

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
  protected override settleWaitsForCalls = false;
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

  init(path: string[] = []): void {
    this.initView("shell.tab", { tab: "mockups", path, query: {} }, "wide");
  }

  /** Starts the Mockups pane (views/pane.ts), the work area showing the tab at `path`. */
  initPane(path: string[] = []): void {
    this.initView("shell.pane", { pane: "mockups", tab: "mockups", route: { tab: "mockups", path, query: {} } }, "compact");
  }

  /** The person switches language: the shell resends the pane's `init` with it. */
  changePaneLocale(locale: string, path: string[] = []): void {
    this.initView("shell.pane", { pane: "mockups", tab: "mockups", route: { tab: "mockups", path, query: {} } }, "compact", locale);
  }

  /** The work area moves to `path`: the pane is given its new address. */
  goPane(path: string[]): void {
    this.sendContext({ pane: "mockups", tab: "mockups", route: { tab: "mockups", path, query: {} } });
  }

  /** The tab's address changed. */
  go(path: string[]): void {
    this.sendContext({ tab: "mockups", path, query: {} });
  }
}

// Each test's view ends with the test, as the shell ends a worker, while its shell is still the
// worker scope. Left running, its late writes (a typed draft's, 300 ms on) reached the next test's
// shell, whose answers, numbered from 1 as that view's calls are, answered one of them (a `get`
// failed, and the open mockup's header was drawn half).
afterEach(async () => {
  const last = FakeShell.last;
  FakeShell.last = null;
  if (last === null) return;
  // A test on fake timers is over: the dispose goes by the real ones.
  if (vi.isFakeTimers()) vi.useRealTimers();
  last.post({ t: "dispose" });
  await last.settle();
});

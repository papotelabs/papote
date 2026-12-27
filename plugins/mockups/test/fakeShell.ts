// A stand-in for the shell, to run the Mockups tab (views/tab.ts) in a test: the common FakeShell
// (@papote/plugin-common/testing), with how the tab is `init`ed and given its address. `settle`
// does not wait for a call a test holds, so overlapping loads can be ordered by hand.

import { FakeShell as CommonFakeShell, type Node } from "@papote/plugin-common/testing";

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

  /** A failure drawn in the layout, which the views never do: red text, an error state, a danger banner, a dialog's error line. */
  reds(): Node[] {
    return [...this.all("ui-text", { tone: "danger" }), ...this.all("ui-error-state"), ...this.all("ui-callout", { tone: "danger" }), ...this.all("ui-form-dialog").filter((n) => n.props.error !== undefined)];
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

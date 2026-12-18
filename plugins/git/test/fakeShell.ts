// A stand-in for the shell, to run the Git tab (views/tab.ts) and the Changes pane (views/pane.ts)
// in a test: the common FakeShell (@papote/plugin-common/testing) with how those two views are
// `init`ed and given their context.

import { FakeShell as CommonFakeShell, type Message } from "@papote/plugin-common/testing";

export type { Handler, Message, Node } from "@papote/plugin-common/testing";

export class FakeShell extends CommonFakeShell {
  /** The views' own store (`viewState`), as Papote keeps it for the plugin in the workspace. */
  readonly state = new Map<string, unknown>();

  /** Answers `state-get` and `state-set` from `state`; a value goes as its JSON, as the shell's does. */
  protected override onMessage(message: Message): boolean {
    const m = message as unknown as { t: string; id: number; keys?: string[]; key?: string; value?: unknown };
    if (m.t === "state-get") {
      const keys = m.keys ?? [...this.state.keys()];
      const values = Object.fromEntries(keys.filter((k) => this.state.has(k)).map((k) => [k, JSON.parse(JSON.stringify(this.state.get(k))) as unknown]));
      this.post({ t: "result", id: m.id, ok: true, value: { values } });
      return true;
    }
    if (m.t === "state-set" && typeof m.key === "string") {
      if (m.value === null) this.state.delete(m.key);
      else this.state.set(m.key, m.value);
      this.post({ t: "result", id: m.id, ok: true, value: null });
      return true;
    }
    return false;
  }

  init(path: string[] = [], size = "wide", query: Record<string, string> = {}): void {
    this.initView("shell.tab", { tab: "git", path, query }, size);
  }

  /** `init` of a pane of the Git tab, the work area at `path`. */
  initPane(path: string[] = [], size = "compact", query: Record<string, string> = {}): void {
    this.initView("shell.pane", { pane: "changes", tab: "git", route: { tab: "git", path, query } }, size);
  }

  /** `init` of the Review pane, the work area at `path` with `query`. */
  initReview(path: string[] = [], query: Record<string, string> = {}): void {
    this.initView("shell.pane", { pane: "review", tab: "git", route: { tab: "git", path, query } }, "compact");
  }

  reviewContext(path: string[], query: Record<string, string> = {}): void {
    this.sendContext({ pane: "review", tab: "git", route: { tab: "git", path, query } });
  }

  /** The pane or tab is in front again: the shell's `focus`. */
  focus(): void {
    this.post({ t: "focus" });
  }

  /** `init` sent again with another locale, as the shell does when the person changes it. */
  relocale(locale: string, path: string[] = [], size = "wide", query: Record<string, string> = {}): void {
    this.initView("shell.tab", { tab: "git", path, query }, size, locale);
  }

  /** `settle` stops waiting for answers still out: a test holds one to answer it later. */
  holdCalls(): void {
    this.settleWaitsForCalls = false;
  }

  context(path: string[], query: Record<string, string> = {}): void {
    this.sendContext({ tab: "git", path, query });
  }

  paneContext(path: string[], query: Record<string, string> = {}): void {
    this.sendContext({ pane: "changes", tab: "git", route: { tab: "git", path, query } });
  }
}

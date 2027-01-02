// A stand-in for the shell, to run the Browser tab (views/tab.ts) in a test: the common FakeShell
// (@papote/plugin-common/testing) with how the tab is `init`ed, given its context and shown or hidden,
// and the views' own store (`viewState`) as Papote keeps it for the plugin in the workspace.

import { FakeShell as CommonFakeShell, type ConfigHost, type Handler, type Message } from "@papote/plugin-common/testing";

export type { Handler, Message, Node } from "@papote/plugin-common/testing";

/** Turns of the timer queue: `settle` would wait for a call that is held on purpose. */
export const turns = async (): Promise<void> => { for (let i = 0; i < 10; i += 1) await new Promise((r) => setTimeout(r, 0)); };

export class FakeShell extends CommonFakeShell {
  /** The views' own store, by key; a value goes as its JSON. Shared when a test hands one shell's to the next (a reload of Papote's page). */
  readonly state: Map<string, unknown>;
  /** Each `viewState.get` fails, as when Papote cannot read the store. */
  stateReadFails = false;
  /** Each `viewState.set` fails. */
  stateWriteFails = false;

  constructor(handlers: Record<string, Handler> = {}, host?: ConfigHost, state = new Map<string, unknown>()) {
    super(handlers, host);
    this.state = state;
  }

  /** How many of `records` were looked at by `afterRecords`. */
  private seenRecords = 0;

  /**
   * A prop set to `null` is removed, as the shell's tree does (`setProp`: "null removes it"); one
   * the same batch set again after keeps its value.
   */
  protected override afterRecords(): void {
    for (const r of this.records.slice(this.seenRecords)) {
      if (r.op !== "prop" || r.value !== null) continue;
      const node = this.nodes.get(r.id);
      if (node?.props[r.name] === null) delete node.props[r.name];
    }
    this.seenRecords = this.records.length;
  }

  protected override onMessage(message: Message): boolean {
    const m = message as unknown as { t: string; id: number; keys?: string[]; key?: string; value?: unknown };
    const fail = (what: string) => { this.post({ t: "result", id: m.id, ok: false, error: { code: "unavailable", message: `no store: ${what}` } }); };
    if (m.t === "state-get") {
      if (this.stateReadFails) fail("read");
      else {
        const keys = m.keys ?? [...this.state.keys()];
        const values = Object.fromEntries(keys.filter((k) => this.state.has(k)).map((k) => [k, JSON.parse(JSON.stringify(this.state.get(k))) as unknown]));
        this.post({ t: "result", id: m.id, ok: true, value: { values } });
      }
      return true;
    }
    if (m.t === "state-set" && typeof m.key === "string") {
      if (this.stateWriteFails) fail("write");
      else {
        if (m.value === null) this.state.delete(m.key);
        else this.state.set(m.key, m.value);
        this.post({ t: "result", id: m.id, ok: true, value: null });
      }
      return true;
    }
    return false;
  }

  /** `extra`: more of the context beside the route, such as the shell's `clickedLink`. */
  init(query: Record<string, unknown> = {}, extra: Record<string, unknown> = {}): void {
    this.initView("shell.tab", { tab: "browser", path: [], query, ...extra }, "wide");
  }

  context(query: Record<string, unknown>, extra: Record<string, unknown> = {}): void {
    this.sendContext({ tab: "browser", path: [], query, ...extra });
  }

  /** The shell shows or hides the tab. */
  shown(visible: boolean): void {
    this.post({ t: visible ? "visible" : "hidden" });
  }

  dispose(): void {
    this.post({ t: "dispose" });
  }

  /** The `navigate` messages the tab sent. */
  navigations(): unknown[] {
    return this.sent("navigate");
  }
}

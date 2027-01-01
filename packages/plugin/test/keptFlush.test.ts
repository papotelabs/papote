// The window being hidden (`flush`, view/view.ts `onFlush`): the view's kept state writes its typed
// text at once, while the view keeps running; handlers run after `init` only, never after
// `dispose`. And at dispose, a write still waiting for its answer does not hold back the last one.

import { describe, expect, it, vi } from "vitest";
import { createKeptState } from "../src/view/kept";
import { createView } from "../src/view/view";
import { fakePort } from "./fakePort";

const init = { t: "init", api: 1, slot: "shell.tab", context: { tab: "t", path: [], query: {} }, theme: { mode: "light", tokens: {} }, locale: "en", size: "regular" } as const;
const settle = async () => { for (let i = 0; i < 200; i++) await Promise.resolve(); };
const textOf = (v: unknown) => (typeof v === "string" ? v : undefined);

describe("onFlush", () => {
  it("runs each handler on flush, after init only and never after dispose", () => {
    const { port, shell } = fakePort();
    const v = createView(port);
    const first = vi.fn();
    const second = vi.fn();
    v.onFlush(first);
    v.onFlush(second);
    shell({ t: "flush" });
    expect(first).not.toHaveBeenCalled();
    shell(init);
    shell({ t: "flush" });
    shell({ t: "flush" });
    expect(first).toHaveBeenCalledTimes(2);
    expect(second).toHaveBeenCalledTimes(2);
    shell({ t: "dispose" });
    shell({ t: "flush" });
    expect(first).toHaveBeenCalledTimes(2);
  });
});

describe("keptState on flush and at dispose", () => {
  it("writes the typed text still waiting when the window is hidden, as a normal call", async () => {
    vi.useFakeTimers();
    try {
      const { port, posted, shell } = fakePort();
      const v = createView(port);
      shell(init);
      const kept = createKeptState(v);
      const note = kept.field("note.draft", "", textOf, { typed: true });
      const loading = kept.load();
      shell({ t: "result", id: 1, ok: true, value: { values: {} } });
      await loading;
      note.set("half typed");
      await settle();
      expect(posted.filter((m) => m.t === "state-set")).toEqual([]);
      shell({ t: "flush" });
      await settle();
      expect(posted.filter((m) => m.t === "state-set")).toEqual([{ t: "state-set", id: 2, key: "note.draft", value: "half typed" }]);
      // Written once: the debounce was spent.
      vi.runAllTimers();
      await settle();
      expect(posted.filter((m) => m.t === "state-set")).toHaveLength(1);
    } finally {
      vi.useRealTimers();
    }
  });

  it("posts the last write at dispose though an earlier one was never answered", async () => {
    const { port, posted, shell } = fakePort();
    const v = createView(port);
    shell(init);
    const kept = createKeptState(v);
    const sort = kept.field("tree.sort", "name", textOf);
    const note = kept.field("note.draft", "", textOf, { typed: true });
    const loading = kept.load();
    shell({ t: "result", id: 1, ok: true, value: { values: {} } });
    await loading;
    sort.set("date"); // posted, its answer never comes
    await settle();
    note.set("last words");
    shell({ t: "dispose" });
    await settle();
    expect(posted.filter((m) => m.t === "state-set").map((m) => (m as { key: string }).key)).toEqual(["tree.sort", "note.draft"]);
  });
});

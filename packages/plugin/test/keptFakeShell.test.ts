// The common FakeShell (packages/plugin-common/src/testing) answers the view's store, so a plugin's
// test preloads kept values, reads what the view wrote, and makes the read or a write fail.

import { afterEach, describe, expect, it, vi } from "vitest";
import { FakeShell } from "../../plugin-common/src/testing/fakeShell";

const text = (v: unknown) => (typeof v === "string" ? v : undefined);

/** A fresh view (its own `keptState()`) talking to `shell`. */
async function viewOn(shell: FakeShell) {
  vi.resetModules();
  shell.install();
  const { keptState } = await import("../src/view/stateApi");
  return keptState();
}

afterEach(() => {
  vi.useRealTimers();
  vi.resetModules();
});

describe("FakeShell's view store", () => {
  it("answers a preloaded value and keeps what the view writes", async () => {
    const shell = new FakeShell();
    shell.kept.set("list.sort", "date");
    const kept = await viewOn(shell);
    const sort = kept.field("list.sort", "name", text);
    const mode = kept.field("list.mode", "flat", text);
    await kept.load();
    expect(sort.get()).toBe("date");
    mode.set("tree");
    sort.set("name");
    await shell.settle();
    expect(shell.kept.get("list.mode")).toBe("tree");
    expect(shell.kept.has("list.sort")).toBe(false);
    expect(shell.sent("state-set").map((m) => m.key)).toEqual(["list.mode", "list.sort"]);
  });

  it("writes nothing back over what is kept when the read fails", async () => {
    const shell = new FakeShell();
    shell.kept.set("list.sort", "date");
    shell.keptReadFails = true;
    const kept = await viewOn(shell);
    const sort = kept.field("list.sort", "name", text);
    await kept.load();
    expect(sort.get()).toBe("name");
    await shell.settle();
    expect(shell.sent("state-set")).toEqual([]);
    expect(shell.kept.get("list.sort")).toBe("date");
  });

  it("changes nothing when a write fails", async () => {
    const shell = new FakeShell();
    shell.keptWriteFails = true;
    const kept = await viewOn(shell);
    const sort = kept.field("list.sort", "name", text);
    await kept.load();
    sort.set("date");
    await shell.settle();
    expect(sort.get()).toBe("date");
    expect(shell.kept.has("list.sort")).toBe(false);
  });

  it("never hears an older view: its late write goes to the shell it was made under", async () => {
    const first = new FakeShell();
    const kept = await viewOn(first);
    const sort = kept.field("list.sort", "name", text);
    await kept.load();
    // The next test's shell and view, while the older view is still alive.
    const second = new FakeShell();
    await (await viewOn(second)).load();
    sort.set("date");
    await first.settle();
    await second.settle();
    expect(first.kept.get("list.sort")).toBe("date");
    expect(second.sent("state-set")).toEqual([]);
    expect(second.kept.has("list.sort")).toBe(false);
  });

  it("answers every key when the view asks for all", async () => {
    const shell = new FakeShell();
    shell.kept.set("a", 1);
    shell.kept.set("b", { deep: [1] });
    await viewOn(shell);
    const { viewState } = await import("../src/view/stateApi");
    expect(await viewState.getAll()).toEqual({ a: 1, b: { deep: [1] } });
  });
});

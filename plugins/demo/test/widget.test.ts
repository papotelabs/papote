// The demo's `shell.widget` (views/widget.ts) against a stand-in shell: the label from the
// context, the last roll from the backend, and the shapes a hostile placer or backend may send.

import { describe, expect, it, vi } from "vitest";
import type { History } from "../shared/types.ts";
import { FakeShell, type Handler } from "./fakeShell.ts";

const SLOT = "shell.widget";
const history: History = { count: 2, recent: [{ count: 2, sides: 6, rolls: [4, 5], total: 9 }] };

let shell: FakeShell;

async function start(context: Record<string, unknown> = {}, historyHandler: Handler = () => history): Promise<void> {
  shell = new FakeShell({ history: historyHandler });
  shell.install();
  vi.resetModules();
  await import("../views/widget.ts");
  shell.init(SLOT, context);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

describe("the last-roll widget", () => {
  it("draws the label of the context and the last total", async () => {
    await start({ label: "Dice" });
    expect(shell.text()).toContain("Dice");
    expect(shell.text()).toContain("9");
  });

  it("falls back to its own label when the label is not text", async () => {
    for (const label of [42, null, {}, ["x"]]) {
      await start({ label });
      expect(shell.text()).toContain("Last roll");
    }
  });

  it("ignores a context that has a hostile __proto__ key", async () => {
    await start(JSON.parse('{"__proto__":{"label":"pwned"},"label":"ok"}') as Record<string, unknown>);
    expect(shell.text()).toContain("ok");
    expect(shell.text()).not.toContain("pwned");
  });

  it("says when nothing was rolled yet", async () => {
    await start({}, () => ({ count: 0, recent: [] }));
    expect(shell.text()).toContain("No roll yet");
  });

  it("says it is unavailable when the backend fails or answers garbage", async () => {
    await start({}, () => { throw new Error("down"); });
    expect(shell.text()).toContain("Not available");
    await start({}, () => "garbage");
    expect(shell.text()).toContain("…");
  });

  it("redraws from a rolled event, and reads again when the event is of another shape", async () => {
    await start();
    shell.viewEvent("rolled", { count: 3, recent: [{ count: 1, sides: 20, rolls: [17], total: 17 }] });
    await shell.settle();
    expect(shell.text()).toContain("17");
    const before = shell.calls.length;
    shell.viewEvent("rolled", { count: Number.NaN, recent: "no" });
    await shell.settle();
    expect(shell.calls).toHaveLength(before + 1);
  });

  it("follows the label when the placing view changes the context", async () => {
    await start({ label: "One" });
    shell.context({ label: "Two" });
    await shell.settle();
    expect(shell.text()).toContain("Two");
    shell.context({ label: 7 });
    await shell.settle();
    expect(shell.text()).toContain("Last roll");
  });
});

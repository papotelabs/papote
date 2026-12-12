// The strip's order and Duplicate (step 18, part 2), against a stand-in shell and a fake backend:
// the order read from the layout, a drag (`reorder`), Move left and Move right, Duplicate placed
// after its original, the order sent back to the layout and kept across a re-list and a reload.

import { describe, expect, it } from "vitest";
import { LIVE, backend, handlerCalls, shell, start, tabs, terminal } from "./rig.ts";

const keys = () => tabs().map((t) => t.props.key);
const nodeIds = () => Object.fromEntries(tabs().map((t) => [t.props.key, t.id]));
const announced = () => (shell.sent("announce") as unknown as { text: string }[]).map((m) => m.text);
const errorLine = () => shell.all("ui-text").filter((n) => n.props.tone === "danger").map((n) => shell.textOf(n).trim()).join("");

async function three(layout: string[] = []): Promise<void> {
  await start({}, (b) => {
    b.add("pwsh");
    b.add("cmd", { cwd: "C:\\work\\api" });
    b.add("powershell");
    b.layout = layout;
  });
}

async function menu(action: string, session: string): Promise<void> {
  shell.viewEvent("action", { action, session });
  await shell.settle();
}

describe("the order of the strip", () => {
  it("is the layout's, with sessions it does not name (an agent's) at the end", async () => {
    await three(["t_3", "t_1"]);
    expect(keys()).toEqual(["t_3", "t_1", "t_2"]);
    expect(shell.find("ui-tabs").props.reorderable).toBe(true);
  });

  it("tells the menu which tab is first and last, so Move left and Move right hide at the ends", async () => {
    await three();
    expect(tabs().map((t) => t.props.menuContext)).toEqual([
      { session: "t_1", first: true, last: false, ...LIVE },
      { session: "t_2", first: false, last: false, ...LIVE },
      { session: "t_3", first: false, last: true, ...LIVE },
    ]);
  });

  it("takes a drag, keeps the nodes that did not move, announces it and sends the order to the layout", async () => {
    await three(["t_1", "t_2", "t_3"]);
    const before = nodeIds();
    shell.event(shell.find("ui-tabs"), "reorder", { key: "t_1", to: 2 });
    await shell.settle();
    expect(keys()).toEqual(["t_2", "t_3", "t_1"]);
    expect(nodeIds().t_2).toBe(before.t_2);
    expect(nodeIds().t_3).toBe(before.t_3);
    expect(handlerCalls("order").at(-1)?.args).toEqual({ sessions: ["t_2", "t_3", "t_1"] });
    expect(backend.layout).toEqual(["t_2", "t_3", "t_1"]);
    expect(announced().at(-1)).toBe("PowerShell 7 moved to position 3 of 3");
    expect(tabs().map((t) => [t.props.menuContext as Record<string, unknown>].map((c) => [c.first, c.last])[0])).toEqual([
      [true, false], [false, false], [false, true],
    ]);
  });

  it("ignores a drop that changes nothing", async () => {
    await three();
    shell.event(shell.find("ui-tabs"), "reorder", { key: "t_2", to: 1 });
    await shell.settle();
    expect(handlerCalls("order")).toEqual([]);
  });

  it("moves a tab left and right from the menu, and not past the ends", async () => {
    await three(["t_1", "t_2", "t_3"]);
    await menu("move-left", "t_2");
    expect(keys()).toEqual(["t_2", "t_1", "t_3"]);
    await menu("move-right", "t_1");
    expect(keys()).toEqual(["t_2", "t_3", "t_1"]);
    const sent = handlerCalls("order").length;
    await menu("move-left", "t_2");
    await menu("move-right", "t_1");
    expect(keys()).toEqual(["t_2", "t_3", "t_1"]);
    expect(handlerCalls("order")).toHaveLength(sent);
  });

  it("keeps the order across the re-list, with a new session at the end", async () => {
    await three(["t_1", "t_2", "t_3"]);
    await menu("move-left", "t_3");
    backend.add("cmd", { owner: { kind: "agent" } });
    shell.shown(false);
    shell.shown(true);
    await shell.settle();
    expect(keys()).toEqual(["t_1", "t_3", "t_2", "t_4"]);
  });

  it("keeps the order across a reload of the view", async () => {
    await three(["t_1", "t_2", "t_3"]);
    shell.event(shell.find("ui-tabs"), "reorder", { key: "t_3", to: 0 });
    await shell.settle();
    const kept = [...backend.layout];
    shell.post({ t: "hidden" });
    await three(kept);
    expect(keys()).toEqual(["t_3", "t_1", "t_2"]);
  });

  it("says when the layout refused the order, and keeps the strip's", async () => {
    await three();
    backend.refuseOrder = "the data folder is read-only";
    await menu("move-right", "t_1");
    expect(keys()).toEqual(["t_2", "t_1", "t_3"]);
    expect(errorLine()).toBe("The order of the tabs could not be kept: the data folder is read-only");
  });
});

describe("Duplicate", () => {
  it("starts the same profile in the same folder, right after the original, shown and kept there", async () => {
    await three(["t_1", "t_2", "t_3"]);
    await menu("duplicate", "t_2");
    expect(handlerCalls("create").at(-1)?.args).toEqual({ profile: "cmd", cwd: "C:\\work\\api" });
    expect(keys()).toEqual(["t_1", "t_2", "t_4", "t_3"]);
    expect(terminal().props.session).toBe("t_4");
    expect(tabs().find((t) => t.props.key === "t_4")?.props.current).toBe(true);
    expect(shell.navigations.at(-1)).toEqual({ query: { session: "t_4" }, replace: false });
    expect(backend.layout).toEqual(["t_1", "t_2", "t_4", "t_3"]);
  });

  it("starts in the workspace's folder when the core gave the original none", async () => {
    await start({}, (b) => { b.add("pwsh", { cwd: null }); });
    await menu("duplicate", "t_1");
    expect(handlerCalls("create").at(-1)?.args).toEqual({ profile: "pwsh" });
    expect(keys()).toEqual(["t_1", "t_2"]);
  });

  it("does nothing for a session no longer listed", async () => {
    await three();
    await menu("duplicate", "t_9");
    expect(handlerCalls("create")).toEqual([]);
  });
});

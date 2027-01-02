// The tab strip keeps one `ui-tab` node per tab id (review M1): the shell keys its tab buttons by
// node, so a node rebuilt on each change drops the keyboard focus. A change of one tab updates that
// node's props; a tab that came is inserted at its place, one that went is removed, and the order
// follows the list.

import { describe, expect, it } from "vitest";
import { agentPage, backend, lifecycle, person, settled, shell, start, tabNodes, type World } from "./harness.ts";

lifecycle();

/** The backend reads the list again: the shell hides and shows the tab, which reads at once. */
async function reread(): Promise<void> {
  shell.shown(false);
  shell.shown(true);
  await settled();
}

const ids = () => Object.fromEntries(tabNodes().map((t) => [String(t.props.key), t.id]));
const keys = () => shell.one("ui-tabs").children.map((id) => String(shell.nodes.get(id)?.props.key));
const stripRecords = () => {
  const strip = shell.one("ui-tabs").id;
  return shell.records.filter((r) => (r.op === "insert" || r.op === "remove") && r.parent === strip);
};

describe("the strip as the tabs change", () => {
  it("keeps each tab's node when a title changes, and updates it in place", async () => {
    const w: World = { tabs: [person(1), person(2)], active: "t1" };
    await start(backend(w));
    const before = ids();
    const moves = stripRecords().length;
    if (w.tabs[1]) w.tabs[1].title = "Renamed";
    await reread();
    expect(ids()).toEqual(before);
    expect(stripRecords()).toHaveLength(moves);
    expect(shell.nodes.get(before.t2 ?? "")?.props.label).toBe("Renamed");
  });

  it("keeps the nodes of the tabs that stay when the current tab changes", async () => {
    const w: World = { tabs: [person(1), person(2)], active: "t1" };
    await start(backend(w));
    const before = ids();
    shell.event(shell.one("ui-tabs"), "select", { key: "t2" });
    await settled();
    expect(ids()).toEqual(before);
    expect(shell.nodes.get(before.t2 ?? "")?.props.current).toBe(true);
    expect(shell.nodes.get(before.t1 ?? "")?.props.current).toBe(false);
  });

  it("inserts only a tab that came, at its place, and removes only one that went", async () => {
    const w: World = { tabs: [person(1), person(2), person(3)], active: "t1" };
    await start(backend(w));
    const before = ids();
    w.tabs = [person(1), agentPage("c_abc123def"), person(3)];
    await reread();
    expect(keys()).toEqual(["t1", "c_abc123def", "t3"]);
    const after = ids();
    expect(after.t1).toBe(before.t1);
    expect(after.t3).toBe(before.t3);
    expect(after.t2).toBeUndefined();
    expect(shell.nodes.has(before.t2 ?? "")).toBe(false);
  });

  it("follows a new order", async () => {
    const w: World = { tabs: [person(1), person(2), person(3)], active: "t1" };
    await start(backend(w));
    w.tabs = [person(3), person(1), person(2)];
    await reread();
    expect(keys()).toEqual(["t3", "t1", "t2"]);
    expect(tabNodes()).toHaveLength(3);
    w.tabs = [person(2)];
    await reread();
    expect(keys()).toEqual(["t2"]);
  });

  it("drops a tab's mark when its share ends, on the same node", async () => {
    const w: World = { tabs: [person(1, { shares: [{ conversation: "c_x", level: "read", site: "localhost:5171", duration: "turn" }] })], active: "t1" };
    await start(backend(w));
    const before = ids();
    expect(shell.nodes.get(before.t1 ?? "")?.props.mark).toBeDefined();
    if (w.tabs[0]) w.tabs[0].shares = [];
    await reread();
    expect(ids()).toEqual(before);
    expect(shell.nodes.get(before.t1 ?? "")?.props.mark).toBeUndefined();
  });
});

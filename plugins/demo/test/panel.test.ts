// The demo's Dashboard panel (views/panel.ts) against a stand-in shell, backend and host: what it
// draws, what it rolls, and its setting's round trip through `saveConfig` and the context.

import { describe, expect, it, vi } from "vitest";
import type { History } from "../shared/types.ts";
import { FakeShell, type ConfigHost, type Handler, type Node } from "./fakeShell.ts";

const SLOT = "dashboard.panel";
const ctx = (config: Record<string, unknown> = {}) => ({ instance: "p_1", dashboard: "d_first", columns: 1, rows: "fit", config });
const roll2d6: History = { count: 3, recent: [{ count: 2, sides: 6, rolls: [4, 5], total: 9 }] };

let shell: FakeShell;

async function start(
  config: Record<string, unknown> = {},
  host?: ConfigHost,
  size = "regular",
  history: History = roll2d6,
  roll: Handler = () => ({ count: 1, sides: 20, rolls: [17], total: 17 }),
): Promise<void> {
  shell = new FakeShell({ history: () => history, roll }, host);
  shell.install();
  vi.resetModules();
  await import("../views/panel.ts");
  shell.init(SLOT, ctx(config), size);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function act(node: Node, name: string, payload: unknown = null): Promise<void> {
  shell.event(node, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

const button = () => shell.one("ui-button");

describe("the Dice rolls panel", () => {
  it("draws the last roll and the count from the backend, and the saved dice", async () => {
    await start({ dice: "3d6" });
    expect(shell.one("ui-stat").props).toMatchObject({ label: "Last roll", value: "9", hint: expect.stringContaining("2d6: 4 + 5") as string });
    expect(shell.text()).toContain("3 rolls so far");
    expect(shell.textOf(button())).toBe("Roll 3d6");
    // The stat spans the panel (a stack left to stretch); the button keeps its own width in a row.
    const stack = shell.all("ui-stack").find((n) => n.children.includes(shell.one("ui-stat").id))!;
    expect(stack.props.align).toBeUndefined();
    const row = shell.all("ui-row").find((n) => n.children.includes(button().id));
    expect(row).toBeDefined();
    expect(stack.children).toContain(row!.id);
    expect(shell.one("ui-segmented").props).toMatchObject({ value: "3d6", label: "Dice this panel rolls" });
  });

  it("is an empty state with Roll as its one action before the first roll, the dice choice under it", async () => {
    await start({}, undefined, "regular", { count: 0, recent: [] });
    const empty = shell.one("ui-empty");
    expect(empty.props).toMatchObject({ icon: "dices", title: "No roll yet", text: "Roll here, or ask the Assistant." });
    expect(empty.children.map((id) => shell.nodes.get(id)?.tag)).toEqual(["ui-button"]);
    expect(button().props.tone).toBe("primary");
    expect(shell.all("ui-stat")).toEqual([]);
    expect(shell.one("ui-segmented").props.value).toBe("2d6");
    await act(button(), "press");
    expect(shell.calls.find((c) => c.handler === "roll")?.args).toEqual({ count: 2, sides: 6 });
  });

  it("says it reads the rolls while nothing was read yet", async () => {
    let answer: (v: unknown) => void = () => undefined;
    shell = new FakeShell({ history: () => new Promise((done) => { answer = done; }) });
    shell.install();
    vi.resetModules();
    await import("../views/panel.ts");
    shell.init(SLOT, ctx());
    await vi.waitFor(() => expect(shell.one("ui-empty").props.title).toBe("Reading the rolls…"));
    expect(shell.one("ui-spinner").props.label).toBe("Reading the rolls…");
    answer(roll2d6);
    await shell.settle();
    expect(shell.one("ui-stat").props.value).toBe("9");
  });

  it("tells a failed first read in a toast, says the rolls are not loaded, and reads again on Retry", async () => {
    let fail = true;
    shell = new FakeShell({ history: () => { if (fail) throw new Error("backend gone"); return roll2d6; } });
    shell.install();
    vi.resetModules();
    await import("../views/panel.ts");
    shell.init(SLOT, ctx());
    await shell.settle();
    expect(shell.told("danger")).toEqual(["Could not read the rolls: backend gone"]);
    expect(shell.text()).toContain("Rolls not loaded");
    expect(shell.reds()).toEqual([]);
    fail = false;
    await act(button(), "press");
    expect(shell.one("ui-stat").props.value).toBe("9");
  });

  it("tells a failed roll in a toast, not in the panel", async () => {
    await start({}, undefined, "regular", roll2d6, () => { throw new Error("dice broke"); });
    await act(button(), "press");
    expect(shell.told("danger")).toEqual(["The roll failed: dice broke"]);
    expect(shell.text()).not.toContain("dice broke");
    expect(button().props.disabled ?? null).toBeNull();
  });

  it("rolls the saved dice and redraws from the rolled event", async () => {
    await start({ dice: "1d20" });
    await act(button(), "press");
    expect(shell.calls.find((c) => c.handler === "roll")?.args).toEqual({ count: 1, sides: 20 });
    shell.viewEvent("rolled", { count: 4, recent: [{ count: 1, sides: 20, rolls: [17], total: 17 }] });
    await shell.settle();
    expect(shell.one("ui-stat").props.value).toBe("17");
    expect(shell.text()).toContain("4 rolls so far");
  });

  it("keeps the same Roll button through a roll and a new dice choice, so its focus stays", async () => {
    await start();
    const before = button().id;
    await act(button(), "press");
    shell.viewEvent("rolled", { count: 4, recent: [{ count: 1, sides: 20, rolls: [17], total: 17 }] });
    await shell.settle();
    expect(shell.one("ui-stat").props).toMatchObject({ value: "17", hint: expect.stringContaining("1d20: 17") as string });
    expect(shell.text()).toContain("4 rolls so far");
    expect(button().id).toBe(before);
    expect(button().props.disabled ?? null).toBeNull();
    shell.context(ctx({ dice: "1d20" }));
    await shell.settle();
    expect(shell.textOf(button())).toBe("Roll 1d20");
    expect(button().id).toBe(before);
  });

  it("keeps the Retry button when a read fails again", async () => {
    shell = new FakeShell({ history: () => { throw new Error("backend gone"); } });
    shell.install();
    vi.resetModules();
    await import("../views/panel.ts");
    shell.init(SLOT, ctx());
    await shell.settle();
    const retry = button().id;
    await act(button(), "press");
    expect(shell.told("danger")).toHaveLength(2);
    expect(shell.text()).toContain("Rolls not loaded");
    expect(button().id).toBe(retry);
  });

  it("reads a config of another shape as the default", async () => {
    await start({ dice: "99d99", junk: true });
    expect(shell.textOf(button())).toBe("Roll 2d6");
  });

  it("saves a new choice, and follows it once the dashboard sends it back", async () => {
    await start();
    await act(shell.one("ui-segmented"), "change", { value: "1d20" });
    expect(shell.configs).toEqual([{ dice: "1d20" }]);
    // A quick save says nothing: the button tells once the dashboard sends the dice back.
    expect(shell.text()).not.toContain("Sav");
    expect(shell.told()).toEqual([]);
    // The button follows the saved settings only: the context brings them.
    expect(shell.textOf(button())).toBe("Roll 2d6");
    shell.context(ctx({ dice: "1d20" }));
    await shell.settle();
    expect(shell.textOf(button())).toBe("Roll 1d20");
    expect(shell.one("ui-segmented").props.value).toBe("1d20");
  });

  it("puts the choice back and says why when the dashboard refuses", async () => {
    await start({}, () => ({ code: "refused", message: "Too large: at most 16 KB." }));
    await act(shell.one("ui-segmented"), "change", { value: "3d6" });
    expect(shell.told("danger")).toEqual(["Not saved: Too large: at most 16 KB."]);
    expect(shell.reds()).toEqual([]);
    expect(shell.one("ui-segmented").props.value).toBe("2d6");
    expect(shell.textOf(button())).toBe("Roll 2d6");
  });

  it("says so when no dashboard hosts it", async () => {
    await start({}, () => ({ code: "no-host", message: "No host." }));
    await act(shell.one("ui-segmented"), "change", { value: "3d6" });
    expect(shell.told("danger")).toEqual(["Not saved: this panel is not on a dashboard."]);
  });

  it("ignores a choice it does not offer, and the one already saved", async () => {
    await start();
    await act(shell.one("ui-segmented"), "change", { value: "7d7" });
    await act(shell.one("ui-segmented"), "change", { value: "2d6" });
    expect(shell.configs).toEqual([]);
  });

  it("survives the page being built again during a roll", async () => {
    let release: () => void = () => undefined;
    const held = new Promise<void>((done) => {
      release = done;
    });
    await start({}, undefined, "regular", roll2d6, async () => {
      await held;
      return { count: 1, sides: 20, rolls: [17], total: 17 };
    });
    shell.event(button(), "press");
    await new Promise((r) => setTimeout(r, 20));
    // Another language while the call runs: the panel is built again, its first nodes removed.
    shell.relocale(SLOT, ctx(), "fr");
    await new Promise((r) => setTimeout(r, 20));
    release();
    await shell.settle();
    expect(shell.refused).toEqual([]);
    expect(shell.one("ui-segmented").props.value).toBe("2d6");
    expect(button().props.disabled).toBeFalsy();
  });

  it("asks the shell to draw the choice as a select when narrow, and is not drawn again when resized", async () => {
    await start({}, undefined, "compact");
    expect(shell.one("ui-segmented").props).toMatchObject({ collapse: true, value: "2d6" });
    expect(shell.all("ui-select")).toEqual([]);
    const before = shell.one("ui-segmented").id;
    shell.resize(SLOT, ctx(), "regular");
    await shell.settle();
    expect(shell.refused).toEqual([]);
    expect(shell.one("ui-segmented").id).toBe(before);
    expect(shell.one("ui-stat").props.value).toBe("9");
  });
});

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
    expect(shell.one("ui-segmented").props).toMatchObject({ value: "3d6", label: "Dice this panel rolls" });
  });

  it("says when nothing was rolled yet", async () => {
    await start({}, undefined, "regular", { count: 0, recent: [] });
    expect(shell.one("ui-stat").props).toMatchObject({ value: "No roll yet", hint: "Roll here, or ask the Assistant." });
    expect(shell.text()).toContain("0 rolls so far");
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

  it("reads a config of another shape as the default", async () => {
    await start({ dice: "99d99", junk: true });
    expect(shell.textOf(button())).toBe("Roll 2d6");
  });

  it("saves a new choice, and follows it once the dashboard sends it back", async () => {
    await start();
    await act(shell.one("ui-segmented"), "change", { value: "1d20" });
    expect(shell.configs).toEqual([{ dice: "1d20" }]);
    expect(shell.text()).toContain("Saved with this panel.");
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
    expect(shell.text()).toContain("Not saved: Too large: at most 16 KB.");
    expect(shell.one("ui-segmented").props.value).toBe("2d6");
    expect(shell.textOf(button())).toBe("Roll 2d6");
  });

  it("says so when no dashboard hosts it", async () => {
    await start({}, () => ({ code: "no-host", message: "No host." }));
    await act(shell.one("ui-segmented"), "change", { value: "3d6" });
    expect(shell.text()).toContain("Not saved: this panel is not on a dashboard.");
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

// Two of the page's controls against a stand-in shell and backend: the header's "+" of New
// dashboard (views/bar.ts), and a todo's checkbox, whose look follows the tick at once
// (views/todos.ts).

import { beforeEach, describe, expect, it, vi } from "vitest";
import type { DashboardData, PanelData } from "../shared/types.ts";
import { FakeBackend } from "./fakeBackend.ts";
import { FakeShell, type Node } from "./fakeShell.ts";
import "./loadDashboard.ts";

let shell: FakeShell;
let backend: FakeBackend;

async function start(b: FakeBackend, size = "wide"): Promise<void> {
  backend = b;
  shell = new FakeShell(b.handlers());
  shell.install();
  vi.resetModules();
  await import("../views/dashboard.ts");
  shell.init([], size);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

const dash = (id: string, name: string, panels: PanelData[] = []): DashboardData => ({ id, name, icon: "kanban", panels });
const act = async (n: Node, name = "press", payload: unknown = null) => {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
};
/** The ⋯ menu's entries, `key`, then `:off` when disabled. */
const items = () => (shell.one("ui-page-toolbar").props.items as { key: string; disabled?: boolean }[]).map((i) => `${i.key}${i.disabled === true ? ":off" : ""}`);

beforeEach(() => {
  vi.useRealTimers();
});

describe("New dashboard", () => {
  it("is the strip's +, at every width, and not in the menu", async () => {
    for (const size of ["wide", "compact"]) {
      await start(new FakeBackend([dash("d_1", "Today"), dash("d_2", "Release")]), size);
      const strip = shell.one("ui-tabs");
      expect(strip.props).toMatchObject({ addLabel: "New dashboard" });
      expect(strip.props.collapse).toBeUndefined();
      expect(strip.events).toContain("add");
      expect(items()).not.toContain("new");
      await act(strip, "add");
      expect(shell.calls.some((c) => c.handler === "dashboard.create")).toBe(true);
      expect(shell.sent("navigate").at(-1)).toMatchObject({ path: ["d_3"] });
    }
  });

  it("at the limit, leaves the strip without its + and the menu with New dashboard disabled, and gets it back under it", async () => {
    const b = new FakeBackend([dash("d_1", "Today"), dash("d_2", "Release")]);
    b.limits.maxDashboards = 2;
    await start(b);
    const strip = () => shell.one("ui-tabs");
    expect(strip().props.addLabel).toBeUndefined();
    expect(strip().events).not.toContain("add");
    expect(items()).toEqual(["add-panel", "details", "left:off", "right", "new:off", "delete"]);
    // Reordering and its keys stay.
    expect(strip().props).toMatchObject({ reorderable: true, keys: ["Alt+ArrowLeft", "Alt+ArrowRight"] });

    backend.limits.maxDashboards = 3;
    backend.version += 1;
    shell.viewEvent("changed", { version: backend.v });
    await shell.settle();
    expect(strip().props.addLabel).toBe("New dashboard");
    expect(items()).not.toContain("new");
  });
});

describe("the header's strip", () => {
  it("stays the same nodes when another dashboard is shown or renamed: its scroll and focus are kept", async () => {
    await start(new FakeBackend([dash("d_1", "Today"), dash("d_2", "Release"), dash("d_3", "Ops")]));
    const ids = () => [shell.one("ui-page-toolbar").id, shell.one("ui-tabs").id, ...shell.all("ui-tab").map((t) => t.id)];
    const before = ids();
    await act(shell.one("ui-tabs"), "select", { key: "d_3" });
    expect(shell.sent("navigate").at(-1)).toMatchObject({ path: ["d_3"] });
    shell.context(["d_3"]);
    await shell.settle();
    expect(shell.one("ui-tab", { current: true }).props.label).toBe("Ops");
    expect(shell.one("ui-page-toolbar").props.overflowLabel).toBe("Actions for Ops");
    expect(items()).toEqual(["add-panel", "details", "left", "right:off", "delete"]);
    expect(ids()).toEqual(before);
  });

  it("disables what acts on the shown dashboard while none is shown, and gives it back with one", async () => {
    await start(new FakeBackend([dash("d_1", "Today"), dash("d_2", "Release")]));
    const bar = () => shell.one("ui-page-toolbar");
    shell.context(["d_9"]);
    await shell.settle();
    expect(shell.one("ui-empty").props.title).toBe("No such dashboard");
    expect(items()).toEqual(["add-panel:off", "details:off", "left:off", "right:off", "delete:off"]);
    expect(bar().props.overflowLabel).toBe("Dashboard actions");
    // The strip and its "+" stay: New dashboard does not need one shown.
    expect(shell.one("ui-tabs").events).toContain("add");

    shell.context(["d_2"]);
    await shell.settle();
    expect(items()).toEqual(["add-panel", "details", "left", "right:off", "delete"]);
    expect(bar().props.overflowLabel).toBe("Actions for Release");
  });
});

describe("a Todos panel", () => {
  const todos = (done: boolean): PanelData => ({ id: "p_t", plugin: "dashboard", panel: "todos", title: "Todos", width: 1, height: 3, column: 1, row: 1, config: { items: [{ id: "t_1", text: "a", done }] } });

  it("strikes a done item, and the ticked one at once", async () => {
    await start(new FakeBackend([dash("d_1", "Today", [todos(true)])]));
    expect(shell.one("ui-checkbox").props).toMatchObject({ checked: true, done: true });
    await act(shell.one("ui-checkbox"), "change", { checked: false });
    expect(shell.one("ui-checkbox").props).toMatchObject({ checked: false });
    expect(shell.one("ui-checkbox").props.done).toBeUndefined();
  });

  it("puts the box and its look back when the tick is not saved", async () => {
    await start(new FakeBackend([dash("d_1", "Today", [todos(false)])]));
    const box = shell.one("ui-checkbox");
    expect(box.props.done).toBeUndefined();
    box.props.checked = true; // what the shell's own checkbox did when clicked
    backend.failNext = "disk full";
    await act(box, "change", { checked: true });
    const looks = (shell.records as { id?: string; name?: string; value?: unknown }[]).filter((r) => r.id === box.id && r.name === "done").map((r) => r.value);
    expect(looks).toEqual([true, false]);
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "dashboard-save", tone: "danger", text: "Could not save the todos: disk full" })]);
    expect(shell.one("ui-checkbox").props).toMatchObject({ checked: false, done: false });
  });
});

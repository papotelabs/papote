// The chooser's list and its search (views/chooser.ts): every panel in one list, under its
// plugin's heading, filtered by the field over it, whose ↓ ↑ Home End move the list's choice and
// whose Enter adds it.

import { describe, expect, it, vi } from "vitest";
import type { DashboardData, SlotList } from "../shared/types.ts";
import { matching } from "../views/chooser.ts";
import { chooserGroups } from "../views/model.ts";
import { words } from "../views/strings.ts";
import { FakeBackend } from "./fakeBackend.ts";
import { FakeShell } from "./fakeShell.ts";
import "./loadDashboard.ts";

const w = words("en");

describe("what the list shows", () => {
  const list: SlotList = {
    contributions: [
      { plugin: "runner", id: "runs", title: "Runs", priority: 0, entry: { description: "The latest runs.", width: 4, height: 3 } },
      { plugin: "git", id: "log", title: "git", priority: 0, entry: {} },
    ],
    unavailable: [],
    errors: [],
    plugins: [{ id: "dashboard", name: "Dashboard" }, { id: "runner", name: "Runner" }, { id: "git", name: "Git" }],
    withheld: [],
    notAdded: [],
  };
  const groups = chooserGroups(w, list);

  it("heads each plugin's panels, but not a plugin's one panel of its own name; the size ends the row, capped to the slot", () => {
    const all = matching(w, groups, 2, "");
    expect(all.groups).toEqual([{ key: "dashboard", label: "Dashboard" }, { key: "runner", label: "Runner" }]);
    expect(all.options.slice(-2)).toEqual([
      { value: "6", label: "git", trailing: "Half · Fits its content", group: "git" },
      { value: "7", label: "Runs", trailing: "Half · 3 rows", group: "runner", detail: "The latest runs." },
    ]);
    expect(matching(w, groups, null, "").options.at(-1)?.trailing).toBe("Full · 3 rows");
  });

  it("searches the title, the sentence and the plugin's name, whatever the case", () => {
    expect(matching(w, groups, null, " LATEST ").options.map((o) => o.label)).toEqual(["Runs"]);
    expect(matching(w, groups, null, "dashboard").choices.map((c) => c.plugin)).toEqual(new Array(6).fill("dashboard"));
    expect(matching(w, groups, null, "runner").groups).toEqual([{ key: "runner", label: "Runner" }]);
    expect(matching(w, groups, null, "zzz")).toEqual({ options: [], groups: [], choices: [] });
  });
});

describe("the search field", () => {
  it("is focused, filters the list as typed, moves its choice with the arrows and adds it with Enter", async () => {
    const b = new FakeBackend([{ id: "d_1", name: "Today", icon: "kanban", panels: [] }] satisfies DashboardData[]);
    const shell = new FakeShell(b.handlers());
    shell.install();
    vi.resetModules();
    await import("../views/dashboard.ts");
    shell.init();
    await shell.settle();
    shell.event(shell.byText("ui-button", "Add a panel"), "press");
    await shell.settle();
    const field = shell.one("ui-text-field", { label: "Search panels", labelHidden: true, search: true, autoFocus: true });
    const list = shell.one("ui-listbox", { label: "Panels" });
    const does = async (name: string, payload: unknown) => {
      shell.event(field, name, payload);
      await shell.settle();
      return list.props.value;
    };
    expect(field.props.keys).toEqual(["ArrowDown", "ArrowUp", "Home", "End"]);
    const moved: unknown[] = [];
    for (const name of ["ArrowDown", "End", "ArrowDown", "ArrowUp", "Home", "ArrowUp"]) moved.push(await does("key", { name, mods: { ctrl: false, shift: false, alt: false, meta: false } }));
    expect(moved).toEqual(["1", "5", "5", "4", "0", "0"]);

    // Nothing matches: the list is empty, a line says so, and Enter adds nothing.
    await does("input", { value: "zzz" });
    await does("submit", { value: "zzz" });
    expect(list.props.options).toEqual([]);
    expect(shell.textOf(shell.one("ui-popover", { open: true }))).toContain("No panel matches “zzz”.");
    expect(shell.calls.some((c) => c.handler === "dashboard.save")).toBe(false);

    expect(await does("input", { value: "todos" })).toBe("0");
    expect((list.props.options as { label: string }[]).map((o) => o.label)).toEqual(["Todos"]);
    expect(shell.textOf(shell.one("ui-popover", { open: true }))).not.toContain("No panel matches");
    await does("submit", { value: "todos" });
    expect(b.dashboards[0]?.panels.map((p) => p.panel)).toEqual(["todos"]);
    expect(shell.all("ui-popover", { open: true })).toHaveLength(0);
    expect(shell.refused).toEqual([]);
  });
});

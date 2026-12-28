// The view's pure decisions: panel states, the chooser's groups, counts, order, ids, sizes, and
// the checks on what the backend answers.

import { describe, expect, it } from "vitest";
import { asReadAnswer, asSlotList, entrySize, todoItems, type PanelData, type SlotList } from "../shared/types.ts";
import { chooserGroups, deleteCounts, deleteWords, newId, panelState, removeAsks, removeOnly, reordered, sizeWords, slotWords, type PanelState } from "../views/model.ts";
import { words } from "../views/strings.ts";

const w = words("en");

function panel(plugin: string, kind: string, config: Record<string, unknown> = {}): PanelData {
  return { id: `p_${kind}`, plugin, panel: kind, title: kind, width: 2, height: 3, column: 1, row: 1, config };
}

const list: SlotList = {
  contributions: [
    { plugin: "runner", id: "runs", title: "Runs", priority: 0, entry: { description: "The latest runs.", width: 2, height: 3 } },
    { plugin: "git", id: "log", priority: 0, entry: { width: 9, height: "tall" } },
  ],
  unavailable: [{ plugin: "security", reason: "failed", message: "exit code 101" }],
  errors: [{ plugin: "runner", contribution: "old", message: "\"width\" must be integer" }],
  // In the order added: Git before Runner, and Security last.
  plugins: [
    { id: "dashboard", name: "Dashboard" },
    { id: "git", name: "Git" },
    { id: "runner", name: "Runner" },
    { id: "security", name: "Security" },
  ],
  withheld: [{ plugin: "runner", id: "svn", reason: "when" }],
  notAdded: [{ id: "demo", name: "Demo" }],
};

describe("panelState", () => {
  it("draws the own panels, and a lent one by the list", () => {
    expect(panelState(panel("dashboard", "note"), null).kind).toBe("note");
    expect(panelState(panel("dashboard", "todos"), null).kind).toBe("todos");
    // The conversation panels are the Dashboard's own: drawn before the list of lent panels is known.
    expect(panelState(panel("dashboard", "spend"), null)).toEqual({ kind: "conversations", panel: "spend" });
    expect(panelState(panel("dashboard", "chat"), list).kind).toBe("not-offered");
    expect(panelState(panel("runner", "runs"), null).kind).toBe("loading");
    expect(panelState(panel("runner", "runs"), list)).toEqual({ kind: "lent", name: "Runner" });
    expect(panelState(panel("security", "findings"), list)).toEqual({ kind: "failed", name: "Security", message: "exit code 101" });
    expect(panelState(panel("runner", "runs"), { error: "down" })).toEqual({ kind: "list-failed", reason: "down" });
  });

  it("tells the states apart in the spec's order: not added, failed, drawn, switched off, broken, no longer offered", () => {
    expect(panelState(panel("github", "prs"), list)).toEqual({ kind: "not-added", name: "github" });
    expect(panelState(panel("runner", "svn"), list)).toEqual({ kind: "switched-off", name: "Runner" });
    expect(panelState(panel("runner", "old"), list)).toEqual({ kind: "broken", name: "Runner", message: "\"width\" must be integer" });
    expect(panelState(panel("runner", "gone"), list)).toEqual({ kind: "not-offered", name: "Runner" });
    // A removed plugin the core still knows is named; one it does not know shows its id.
    expect(panelState(panel("demo", "rolls"), list)).toEqual({ kind: "not-added", name: "Demo" });
    // A failed plugin wins over its entries; a plugin not added wins over all.
    expect(panelState(panel("security", "svn"), { ...list, withheld: [{ plugin: "security", id: "svn", reason: "when" }] }).kind).toBe("failed");
    expect(panelState(panel("runner", "runs"), { ...list, plugins: [] }).kind).toBe("not-added");
    for (const kind of ["not-added", "switched-off", "broken", "not-offered"]) expect(removeOnly({ kind, name: "x", message: "" } as PanelState)).toBe(true);
    expect(removeOnly({ kind: "failed", name: "x", message: "" })).toBe(false);
  });
});

describe("chooserGroups", () => {
  it("puts the Dashboard's own first, then each lender by its name whatever the case and the order added, a failed one with its reason", () => {
    const groups = chooserGroups(w, { ...list, plugins: [{ id: "security", name: "Security" }, { id: "runner", name: "runner" }, ...list.plugins.slice(0, 2)] });
    expect(groups.map((g) => g.plugin)).toEqual(["dashboard", "git", "runner", "security"]);
    groups.splice(0, 4, ...chooserGroups(w, list));
    expect(groups.map((g) => g.title)).toEqual(["Dashboard", "Git", "Runner", "Security"]);
    expect(groups[0]?.choices.map((c) => c.panel)).toEqual(["note", "todos", "needs-you", "working", "spend", "by-tag"]);
    expect(groups[0]?.choices.slice(2).map((c) => `${c.width}·${c.height}`)).toEqual(["2·fit", "2·fit", "2·fit", "1·fit"]);
    expect(groups[2]?.choices[0]).toMatchObject({ title: "Runs", width: 2, height: 3, description: "The latest runs." });
    // An entry's size out of range falls back on half and fitting; a missing title on the id.
    expect(groups[1]?.choices[0]).toMatchObject({ title: "log", width: 2, height: "fit" });
    expect(groups[3]).toMatchObject({ failure: "exit code 101", choices: [] });
  });
});

describe("counts and questions", () => {
  const items = { items: [{ id: "t_1", text: "a", done: true }, { id: "t_2", text: "b", done: false }] };
  it("counts what a delete takes", () => {
    const d = { id: "d_1", name: "D", icon: "kanban", panels: [panel("dashboard", "todos", items), panel("runner", "runs")] };
    expect(deleteCounts(d)).toEqual({ panels: 2, todos: 2 });
    expect([1, 10].map((panels) => deleteWords(w, { panels, todos: 0 }))).toEqual(["Its 1 panel is deleted too.", "Its 10 panels are deleted too."]);
  });
  it("asks before removing what the person wrote", () => {
    expect(removeAsks(panel("dashboard", "todos", items))).toEqual({ items: 2 });
    expect(removeAsks(panel("dashboard", "todos", { items: [] }))).toBeNull();
    expect(removeAsks(panel("dashboard", "note", { text: "hi" }))).toEqual({ note: true });
    expect(removeAsks(panel("dashboard", "note", { text: "  " }))).toBeNull();
    expect(removeAsks(panel("runner", "runs"))).toBeNull();
  });
});

describe("words", () => {
  it("says sizes and free slots with plurals", () => {
    expect(sizeWords(w, 2, 3)).toBe("Half · 3 rows");
    expect(sizeWords(w, 1, "fit")).toBe("Quarter · Fits its content");
    expect(slotWords(w, { row: 1, rows: 1, column: 1, columns: 4 })).toBe("4 columns free");
    expect(slotWords(w, { row: 1, rows: 3, column: 1, columns: 1 })).toBe("1 column · 3 rows free");
    expect(w.plural("removeTodos", 1)).toBe("Its 1 todo is deleted too.");
  });
});

describe("order and ids", () => {
  it("moves one dashboard and refuses past an end", () => {
    expect(reordered(["a", "b", "c"], "c", 0)).toEqual(["c", "a", "b"]);
    expect(reordered(["a", "b"], "a", -1)).toBeNull();
  });
  it("makes prefixed ULIDs", () => {
    expect(newId("p", 0, new Uint8Array(10))).toBe("p_00000000000000000000000000");
    expect(newId("p")).toMatch(/^p_[0-9A-HJKMNP-TV-Z]{26}$/);
  });
});

describe("checks on the backend's answers", () => {
  it("accepts a read answer and refuses a malformed panel", () => {
    const good = { state: "ok", version: "abc", dashboards: [{ id: "d_1", name: "D", icon: "kanban", panels: [panel("runner", "runs")] }], limits: { maxPanels: 4 } };
    expect(asReadAnswer(good)?.limits).toEqual({ maxDashboards: 9, maxPanels: 4, maxConfigKB: 16 });
    const bad = { ...good, dashboards: [{ ...good.dashboards[0], panels: [{ ...panel("runner", "runs"), width: 7 }] }] };
    expect(asReadAnswer(bad)).toBeNull();
    expect(asReadAnswer({ state: "odd", version: "", dashboards: [] })).toBeNull();
  });
  it("keeps the well-formed contributions only", () => {
    expect(asSlotList({ contributions: [{ plugin: "a", id: "b" }, { id: "x" }], unavailable: [] })?.contributions).toHaveLength(1);
    expect(asSlotList(null)).toBeNull();
  });
  it("reads the plugins, withheld and errors, as empty when an older core leaves them out", () => {
    const l = asSlotList({
      contributions: [],
      plugins: [{ id: "runner", name: "Runner" }, { id: "git", name: "" }, { name: "no id" }, 3],
      withheld: [{ plugin: "runner", id: "svn", reason: "when" }, { plugin: "runner" }],
      errors: [{ plugin: "runner", contribution: "old", message: "bad" }],
    });
    expect(l?.plugins).toEqual([{ id: "runner", name: "Runner" }, { id: "git", name: "git" }]);
    expect(l?.withheld).toEqual([{ plugin: "runner", id: "svn", reason: "when" }]);
    expect(l?.errors).toEqual([{ plugin: "runner", contribution: "old", message: "bad" }]);
    expect(asSlotList({ contributions: [] })).toEqual({ contributions: [], unavailable: [], errors: [], plugins: [], withheld: [], notAdded: [] });
    expect(asSlotList({ contributions: [], notAdded: [{ id: "demo", name: "Demo" }, { id: "x", name: " " }, 3] })?.notAdded).toEqual([{ id: "demo", name: "Demo" }, { id: "x", name: "x" }]);
  });
  it("reads todo items and entry sizes strictly", () => {
    expect(todoItems({ items: [{ id: "t_1", text: "a", done: false }] })).toHaveLength(1);
    expect(todoItems({ items: [{ id: "t_1", text: "a" }] })).toBeNull();
    expect(entrySize({ width: 3, height: 8 })).toEqual({ width: 3, height: 8 });
  });
});

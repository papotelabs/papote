// What the Dashboard keeps of what the person typed (views/drafts.ts, note.ts, automationForm.ts,
// todos.ts, convBody.ts, dialogs.ts, page.ts): the view is stopped (a tab switch) and started again
// on what it kept, and each editor, field and the details dialog comes back with its text; a draft
// goes once saved or cancelled, and with its panel or dashboard.

import { beforeEach, describe, expect, it, vi } from "vitest";
import type { DashboardData, PanelData } from "../shared/types.ts";
import { FakeBackend } from "./fakeBackend.ts";
import { FakeShell, type Node } from "./fakeShell.ts";
import "./loadDashboard.ts";

let shell: FakeShell;

const panel = (id: string, kind: string, title: string, config: Record<string, unknown> = {}, height: PanelData["height"] = "fit", row = 1): PanelData =>
  ({ id, plugin: "dashboard", panel: kind, title, width: 2, height, column: 1, row, config });

const dashboards = (): DashboardData[] => [
  { id: "d_1", name: "Today", icon: "kanban", panels: [panel("p_n", "note", "Markets", { text: "# Hi" }), panel("p_t", "todos", "Todos", { items: [] }, 3, 2), panel("p_g", "by-tag", "Tagged", { tag: "x" }, "fit", 5)] },
  { id: "d_2", name: "Later", icon: "kanban", panels: [] },
];

/** Starts the tab on `kept` (what Papote kept for the plugin). */
async function start(kept: Map<string, unknown> = new Map()): Promise<void> {
  const backend = new FakeBackend(dashboards());
  shell = new FakeShell({ ...backend.handlers(), "conversations.list": () => ({ conversations: [], total: 0, caps: { maxStepsPerTurn: 40, maxCostPerTurn: 0 } }) });
  for (const [k, v] of kept) shell.kept.set(k, v);
  shell.install();
  vi.resetModules();
  await import("../views/dashboard.ts");
  shell.init(["d_1"]);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** The tab is left and shown again: a new view on what the last one kept. */
async function comeBack(): Promise<void> {
  shell.post({ t: "dispose" });
  await shell.settle();
  await start(new Map(shell.kept));
}

const act = async (n: Node, name = "press", payload: unknown = null) => {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
};
const field = (tag: string, label: string): Node => shell.one(tag, { label });
const type = (tag: string, label: string, value: string) => act(field(tag, label), "input", { value });

beforeEach(() => {
  vi.useRealTimers();
});

describe("a Note's editors", () => {
  it("opens the text editor again with what was typed, and forgets it once cancelled", async () => {
    await start();
    await act(shell.buttons("Edit text")[0]!);
    await type("ui-text-area", "Text, in Markdown", "# Half written");
    await type("ui-text-field", "Title", "Markets today");
    await comeBack();
    expect(field("ui-text-area", "Text, in Markdown").props).toMatchObject({ value: "# Half written", keep: "note.text:p_n" });
    expect(field("ui-text-field", "Title").props.value).toBe("Markets today");
    await act(shell.buttons("Cancel")[0]!);
    expect(shell.kept.has("note.drafts")).toBe(false);
    expect(shell.all("ui-text-area", { label: "Text, in Markdown" })).toEqual([]);
  });

  it("forgets the text once saved", async () => {
    await start();
    await act(shell.buttons("Edit text")[0]!);
    await type("ui-text-area", "Text, in Markdown", "# Saved");
    await act(shell.buttons("Save")[0]!);
    expect(shell.kept.has("note.drafts")).toBe(false);
    expect(shell.one("ui-markdown").props).toMatchObject({ text: "# Saved", keep: "note:p_n" });
  });

  it("opens the automation form again with what was typed, and forgets it once cancelled", async () => {
    await start();
    await shell.choose("Markets", "Have an agent write it…");
    await type("ui-text-area", "Prompt", "Recap the news.");
    await comeBack();
    expect(field("ui-text-area", "Prompt").props).toMatchObject({ value: "Recap the news.", keep: "note.prompt:p_n" });
    await act(shell.buttons("Cancel")[0]!);
    expect(shell.kept.has("automation.drafts")).toBe(false);
  });
});

describe("the fields of the panels", () => {
  it("keeps the Add a todo text until it is added", async () => {
    await start();
    await type("ui-text-field", "New todo in Todos", "Ship it");
    await comeBack();
    const box = field("ui-text-field", "New todo in Todos");
    expect(box.props.value).toBe("Ship it");
    await act(box, "submit", { value: "Ship it" });
    expect(shell.kept.has("todo.drafts")).toBe(false);
    expect(shell.one("ui-checkbox").props.label).toBe("Ship it");
  });

  it("opens a By tag panel's field again on what was typed, and forgets it once cancelled", async () => {
    await start();
    await act(shell.one("ui-button", { label: "Change tag of Tagged" }));
    await type("ui-text-field", "Tag", "pr-ready");
    await comeBack();
    expect(field("ui-text-field", "Tag").props.value).toBe("pr-ready");
    await act(shell.buttons("Cancel")[0]!);
    expect(shell.kept.has("tag.drafts")).toBe(false);
    expect(shell.all("ui-text-field", { label: "Tag" })).toEqual([]);
  });

  it("drops the drafts of a panel that is gone", async () => {
    await start(new Map<string, unknown>([["todo.drafts", [["p_gone", "Lost"], ["p_t", "Kept"]]]]));
    expect(shell.kept.get("todo.drafts")).toEqual([["p_t", "Kept"]]);
    expect(field("ui-text-field", "New todo in Todos").props.value).toBe("Kept");
  });

  it("keeps the scroll of a fixed-height panel, by panel", async () => {
    await start();
    expect(shell.all("ui-scroll", { keep: "scroll:p_t" })).toHaveLength(1);
  });
});

describe("the details dialog", () => {
  it("opens again on its dashboard with what was typed, and forgets it once closed", async () => {
    await start();
    shell.viewEvent("rename-dashboard");
    await shell.settle();
    await type("ui-text-field", "Name", "Mornings");
    await comeBack();
    const dialog = shell.one("ui-form-dialog", { open: true });
    expect(field("ui-text-field", "Name").props.value).toBe("Mornings");
    await act(dialog, "close");
    expect(shell.kept.has("details.draft")).toBe(false);
  });

  it("drops a draft of another dashboard or of one gone", async () => {
    await start(new Map<string, unknown>([["details.draft", { dashboard: "d_2", name: "X", icon: "kanban" }]]));
    expect(shell.all("ui-form-dialog")).toEqual([]);
    expect(shell.kept.has("details.draft")).toBe(false);
  });
});

// Several scenarios selected in the list (views/scenarioList.ts, tab.ts): the list's multi-selection and
// Ctrl+A, the centre that says how many are selected, and the right-click menu, which acts on the
// selection when the row is part of it and on that row alone otherwise.

import { afterEach, describe, expect, it, vi } from "vitest";
import { act, boot, header } from "./harness.ts";
import type { FakeShell, Node } from "./fakeShell.ts";
import { signIn, signOut } from "./fixtures.ts";

afterEach(() => vi.useRealTimers());

const calls = (shell: FakeShell, handler: string) => shell.calls.filter((c) => c.handler === handler).map((c) => c.args);
const list = (shell: FakeShell): Node => shell.one("ui-tree");
const choose = (shell: FakeShell, selected: string[]) => act(shell, list(shell), "select", { selected });
const rightClick = (shell: FakeShell, key: string) => act(shell, list(shell), "contextmenu", { key, x: 10, y: 20, via: "mouse" });
const entry = (shell: FakeShell, label: string): Node => shell.one("ui-menu-item", { label });

describe("the list's selection", () => {
  it("is declared multiple, with Ctrl/Cmd+A, and a menu of the view's own", async () => {
    const { shell } = await boot();
    expect(list(shell).props).toMatchObject({ multiselect: true, keys: ["Mod+A"] });
  });

  it("shows the last selected scenario in the centre, and says how many are selected", async () => {
    const { shell } = await boot();
    await choose(shell, ["sign-in"]);
    expect(shell.all("ui-page-header")[1]?.props.title).toBe("Sign in");
    await choose(shell, ["sign-in", "sign-out"]);
    expect(shell.all("ui-page-header").some((h) => h.props.title === "2 scenarios selected")).toBe(true);
    expect(shell.byText("ui-button", "Run 2 scenarios")).toBeDefined();
    await choose(shell, ["sign-out"]);
    expect(shell.all("ui-page-header").some((h) => h.props.title === "Sign out")).toBe(true);
  });

  it("selects every scenario the list shows on Ctrl+A", async () => {
    const { shell } = await boot();
    await act(shell, list(shell), "key", { name: "Mod+A" });
    expect(list(shell).props.selected).toEqual(["sign-in", "sign-out", "reset-password"]);
    await act(shell, list(shell), "key", { name: "something else" });
    expect(list(shell).props.selected).toHaveLength(3);
  });

  it("keeps the centre when the selection is emptied", async () => {
    const { shell } = await boot();
    await choose(shell, ["sign-out"]);
    await choose(shell, []);
    expect(shell.all("ui-page-header").some((h) => h.props.title === "Sign out")).toBe(true);
  });

  it("runs the selection from the centre's button, in one conversation", async () => {
    const { shell } = await boot();
    await choose(shell, ["sign-in", "reset-password"]);
    await act(shell, shell.byText("ui-button", "Run 2 scenarios"));
    expect(calls(shell, "createBatch")).toEqual([{ scenarios: ["sign-in", "reset-password"] }]);
    expect(shell.starts()).toHaveLength(1);
    expect(new Set(calls(shell, "attachConversation").map((a) => JSON.stringify(a.conversation))).size).toBe(1);
    expect(header(shell).runAll.props.disabled).toBe(false);
  });
});

describe("the selection's centre, with two scenarios of one name", () => {
  const inA = { ...signIn, id: "a/sign-in", dir: "a" };
  const inB = { ...signIn, id: "b/sign-in", dir: "b" };
  const options = { scenarios: [signOut, inA, inB], runs: [], findings: [] };

  it("runs the scenarios selected now, not the ones before", async () => {
    const { shell } = await boot(options);
    await choose(shell, ["sign-out", "a/sign-in"]);
    await choose(shell, ["sign-out", "b/sign-in"]);
    await act(shell, shell.byText("ui-button", "Run 2 scenarios"));
    expect(calls(shell, "createBatch")).toEqual([{ scenarios: ["sign-out", "b/sign-in"] }]);
  });

  it("deletes the scenarios selected now, not the ones before", async () => {
    const { shell, backend } = await boot(options);
    await choose(shell, ["sign-out", "a/sign-in"]);
    await choose(shell, ["sign-out", "b/sign-in"]);
    await act(shell, shell.byText("ui-button", "Delete 2 scenarios"));
    await act(shell, shell.one("ui-confirm"), "confirm");
    expect(calls(shell, "deleteScenario")).toEqual([{ id: "sign-out" }, { id: "b/sign-in" }]);
    expect(backend.scenarios.map((x) => x.id)).toEqual(["a/sign-in"]);
  });
});

describe("the right-click menu", () => {
  it("acts on the selection when the row is part of it", async () => {
    const { shell } = await boot();
    await choose(shell, ["sign-in", "sign-out"]);
    await rightClick(shell, "sign-out");
    expect(shell.one("ui-menu").props).toMatchObject({ open: true, at: { x: 10, y: 20 }, label: "Selected scenarios" });
    expect(entry(shell, "Edit").props.disabled).toBe(true);
    await act(shell, entry(shell, "Run 2 scenarios"), "select");
    expect(shell.all("ui-menu")).toEqual([]);
    expect(calls(shell, "createBatch")).toEqual([{ scenarios: ["sign-in", "sign-out"] }]);
  });

  it("acts on the row alone, and selects it, when it is not part of the selection", async () => {
    const { shell } = await boot();
    await choose(shell, ["sign-in", "sign-out"]);
    await rightClick(shell, "reset-password");
    expect(list(shell).props.selected).toEqual(["reset-password"]);
    expect(shell.one("ui-menu").props.label).toBe("Reset password");
    await act(shell, entry(shell, "Run"), "select");
    expect(calls(shell, "createRun")).toEqual([{ scenario: "reset-password" }]);
    expect(calls(shell, "createBatch")).toEqual([]);
  });

  it("edits one scenario", async () => {
    const { shell } = await boot();
    await rightClick(shell, "sign-out");
    expect(entry(shell, "Edit").props.disabled).toBe(false);
    await act(shell, entry(shell, "Edit"), "select");
    expect(shell.all("ui-form-dialog").length + shell.all("ui-text-field", { label: "Name" }).length).toBeGreaterThan(0);
  });

  it("deletes the selection after one confirmation, each scenario by itself", async () => {
    const { shell, backend } = await boot();
    await choose(shell, ["sign-in", "sign-out"]);
    await rightClick(shell, "sign-in");
    await act(shell, entry(shell, "Delete 2 scenarios"), "select");
    expect(shell.one("ui-confirm").props).toMatchObject({ title: "Delete 2 scenarios?", confirmLabel: "Delete 2 scenarios", tone: "danger" });
    expect(calls(shell, "deleteScenario")).toEqual([]);
    await act(shell, shell.one("ui-confirm"), "confirm");
    expect(calls(shell, "deleteScenario")).toEqual([{ id: "sign-in" }, { id: "sign-out" }]);
    expect(backend.scenarios.map((x) => x.id)).toEqual(["reset-password"]);
    expect(shell.toasts().at(-1)?.text).toBe("Deleted 2 scenarios.");
  });

  it("deletes one row with the confirmation the tab already uses", async () => {
    const { shell } = await boot();
    await rightClick(shell, "sign-in");
    await act(shell, entry(shell, "Delete"), "select");
    expect(shell.one("ui-confirm").props).toMatchObject({ title: "Delete Sign in?", confirmLabel: "Delete scenario" });
  });

  it("tells a scenario it could not delete and still deletes the others", async () => {
    const { shell, backend } = await boot();
    shell.handlers.deleteScenario = (a) => {
      if (a.id === "sign-in") throw new Error("denied");
      backend.scenarios = backend.scenarios.filter((x) => x.id !== a.id);
      return {};
    };
    await choose(shell, ["sign-in", "sign-out"]);
    await rightClick(shell, "sign-in");
    await act(shell, entry(shell, "Delete 2 scenarios"), "select");
    await act(shell, shell.one("ui-confirm"), "confirm");
    expect(shell.told("danger")).toEqual(["Could not delete Sign in: denied"]);
    expect(shell.toasts().at(-1)?.text).toBe("Deleted Sign out.");
    expect(backend.scenarios.map((x) => x.id)).toEqual(["sign-in", "reset-password"]);
  });

  it("closes on its own close event, and gives a right-click below the rows the top level's menu", async () => {
    const { shell } = await boot();
    await rightClick(shell, "sign-in");
    await act(shell, shell.one("ui-menu"), "close");
    expect(shell.all("ui-menu")).toEqual([]);
    await act(shell, list(shell), "contextmenu", { x: 1, y: 300, via: "mouse" });
    expect(shell.one("ui-menu").props.label).toBe("QA");
    expect(shell.all("ui-menu-item").map((i) => i.props.label)).toEqual(["New scenario here", "New folder"]);
  });
});

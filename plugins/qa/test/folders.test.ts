// Scenarios in folders (views/tree.ts, scenarioList.ts, scenarioMenu.ts, promptDialog.ts, tab.ts):
// the list as a collapsible tree, the filter and the selection through folders, Run on a folder, and
// the menus that move scenarios and create, rename and delete folders.

import { afterEach, describe, expect, it, vi } from "vitest";
import type { ScenarioRow } from "../shared/types.ts";
import { DIR_KEY, cleanDir, idsOfKeys, isEmptyDir, joinPath, lastSegment, parentOf, treeRows, underDir, withParents } from "../views/tree.ts";
import { act, boot, header, rowKeys, showRows } from "./harness.ts";
import { reset, signIn, signOut } from "./fixtures.ts";
import type { FakeShell, Node } from "./fakeShell.ts";

afterEach(() => vi.useRealTimers());

const inAuth = { ...signIn, id: "auth/sign-in", dir: "auth" };
const inLogin = { ...signOut, id: "auth/login/sign-out", dir: "auth/login" };
const options = { scenarios: [inAuth, inLogin, reset], runs: [], findings: [], prepare: (b: { dirs: string[] }) => { b.dirs = ["empty"]; } };

const list = (shell: FakeShell): Node => shell.one("ui-tree");
const rightClick = (shell: FakeShell, key: string) => act(shell, list(shell), "contextmenu", { key, x: 10, y: 20, via: "mouse" });
/** The prompt open (the Ignore dialog is always there, closed). */
const dialog = (shell: FakeShell): Node => shell.one("ui-form-dialog", { open: true });
const entry = (shell: FakeShell, label: string): Node => shell.one("ui-menu-item", { label });
const calls = (shell: FakeShell, handler: string) => shell.calls.filter((c) => c.handler === handler).map((c) => c.args);
const click = (shell: FakeShell, selected: string[]) => act(shell, list(shell), "select", { selected, via: "click", mods: { ctrl: false, shift: false, alt: false } });

describe("the tree's rows", () => {
  it("lists folders before their scenarios, each at its depth, with the empty folders", async () => {
    const { shell } = await boot(options);
    expect(rowKeys(shell)).toEqual(["dir:auth", "dir:auth/login", "auth/login/sign-out", "auth/sign-in", "dir:empty", "reset-password"]);
    const rows = shell.all("ui-list-item");
    expect(rows.map((r) => r.props.depth)).toEqual([0, 1, 2, 1, 0, 0]);
    expect(rows[0]?.props).toMatchObject({ label: "auth", icon: "folder-open", expandable: true, expanded: true });
    expect(shell.text()).toContain("2");
  });

  it("closes and opens a folder with its arrow, and remembers it across reads", async () => {
    const { shell, backend } = await boot(options);
    await act(shell, list(shell), "toggle", { key: "dir:auth", expanded: false });
    await showRows(shell);
    expect(rowKeys(shell)).toEqual(["dir:auth", "dir:empty", "reset-password"]);
    expect(shell.all("ui-list-item")[0]?.props).toMatchObject({ icon: "folder", expanded: false });
    backend.shell?.viewEvent("changed", {});
    await shell.settle();
    await showRows(shell);
    expect(rowKeys(shell)).toEqual(["dir:auth", "dir:empty", "reset-password"]);
    await act(shell, list(shell), "toggle", { key: "dir:auth", expanded: true });
    await showRows(shell);
    expect(rowKeys(shell)).toContain("auth/sign-in");
  });

  it("opens or closes a folder on Enter, and shows a scenario on Enter", async () => {
    const { shell } = await boot(options);
    await act(shell, list(shell), "activate", { key: "dir:auth/login" });
    await showRows(shell);
    expect(rowKeys(shell)).not.toContain("auth/login/sign-out");
    await act(shell, list(shell), "activate", { key: "reset-password" });
    expect(shell.all("ui-page-header").some((h) => h.props.title === "Reset password")).toBe(true);
  });

  it("shows only the matches with their folders open while a filter is on", async () => {
    const { shell } = await boot(options);
    await act(shell, list(shell), "toggle", { key: "dir:auth", expanded: false });
    await act(shell, shell.one("ui-text-field", { label: "Filter" }), "input", { value: "sign out" });
    await showRows(shell);
    expect(rowKeys(shell)).toEqual(["dir:auth", "dir:auth/login", "auth/login/sign-out"]);
    await act(shell, shell.one("ui-text-field", { label: "Filter" }), "input", { value: "" });
    await showRows(shell);
    expect(rowKeys(shell)).toEqual(["dir:auth", "dir:empty", "reset-password"]);
  });

  it("filters by a tag chip through folders too", async () => {
    const { shell } = await boot(options);
    await act(shell, shell.one("ui-chip", { label: "billing" }), "press");
    await showRows(shell);
    expect(rowKeys(shell)).toEqual(["reset-password"]);
  });
});

describe("selecting folders", () => {
  it("selects the scenarios under a folder clicked, and opens or closes it", async () => {
    const { shell } = await boot(options);
    await click(shell, ["dir:auth"]);
    expect(list(shell).props.selected).toEqual(["auth/sign-in", "auth/login/sign-out"]);
    expect(shell.all("ui-page-header").some((h) => h.props.title === "2 scenarios selected")).toBe(true);
    await showRows(shell);
    expect(rowKeys(shell)).toEqual(["dir:auth", "dir:empty", "reset-password"]);
    await click(shell, ["dir:empty"]);
    expect(list(shell).props.selected).toEqual([]);
  });

  it("does not toggle a folder on a click with Ctrl", async () => {
    const { shell } = await boot(options);
    await act(shell, list(shell), "select", { selected: ["dir:auth"], via: "click", mods: { ctrl: true, shift: false, alt: false } });
    await showRows(shell);
    expect(rowKeys(shell)).toContain("auth/sign-in");
  });

  it("runs every scenario under a folder from its Run button", async () => {
    const { shell } = await boot(options);
    await act(shell, shell.one("ui-icon-button", { label: "Run the scenarios in auth" }), "press");
    expect(calls(shell, "createBatch")).toEqual([{ scenarios: ["auth/sign-in", "auth/login/sign-out"] }]);
  });

  it("greys the Run button of an empty folder", async () => {
    const { shell } = await boot(options);
    expect(shell.one("ui-icon-button", { label: "Run the scenarios in empty" }).props.disabled).toBe(true);
  });

  it("selects every scenario on Ctrl+A, folders not included", async () => {
    const { shell } = await boot(options);
    await act(shell, list(shell), "key", { name: "Mod+A" });
    expect(list(shell).props.selected).toEqual(["auth/sign-in", "auth/login/sign-out", "reset-password"]);
    expect(header(shell).runAll.props.disabled).toBe(false);
  });
});

describe("a folder's menu", () => {
  it("offers New scenario here, New sub-folder, Rename and Delete, greyed unless the folder is empty", async () => {
    const { shell } = await boot(options);
    await rightClick(shell, "dir:auth");
    expect(shell.one("ui-menu").props.label).toBe("Folder auth");
    expect(shell.all("ui-menu-item").map((i) => i.props.label)).toEqual(["New scenario here", "New sub-folder", "Rename", "Delete"]);
    expect(entry(shell, "Delete").props.disabled).toBe(true);
    await act(shell, shell.one("ui-menu"), "close");
    await rightClick(shell, "dir:empty");
    expect(entry(shell, "Delete").props.disabled).toBe(false);
  });

  it("deletes an empty folder", async () => {
    const { shell, backend } = await boot(options);
    await rightClick(shell, "dir:empty");
    await act(shell, entry(shell, "Delete"), "select");
    expect(calls(shell, "deleteScenarioDir")).toEqual([{ dir: "empty" }]);
    expect(backend.dirs).toEqual([]);
    expect(shell.told()).toContain("Deleted folder empty.");
    await showRows(shell);
    expect(rowKeys(shell)).not.toContain("dir:empty");
  });

  it("tells a folder change the backend refuses", async () => {
    const { shell, backend } = await boot(options);
    await rightClick(shell, "dir:empty");
    backend.refuse = "denied";
    await act(shell, entry(shell, "Delete"), "select");
    expect(shell.told("danger")).toEqual(["Could not change the folder empty: denied"]);
  });

  it("opens the form with the folder filled in for New scenario here", async () => {
    const { shell } = await boot(options);
    await rightClick(shell, "dir:auth/login");
    await act(shell, entry(shell, "New scenario here"), "select");
    expect(shell.one("ui-combobox", { label: "Folder" }).props.value).toBe("auth/login");
    expect(shell.one("ui-page-header", { title: "New scenario" })).toBeTruthy();
  });

  it("creates a sub-folder from a name typed in a dialog, and asks for a name first", async () => {
    const { shell } = await boot(options);
    await rightClick(shell, "dir:auth");
    await act(shell, entry(shell, "New sub-folder"), "select");
    expect(dialog(shell).props).toMatchObject({ open: true, title: "New sub-folder of auth", submitLabel: "Create folder" });
    await act(shell, dialog(shell), "submit");
    expect(shell.told()).toContain("Give a name.");
    expect(calls(shell, "createScenarioDir")).toEqual([]);
    await act(shell, shell.one("ui-text-field", { label: "Folder name" }), "input", { value: " deep/er " });
    await act(shell, dialog(shell), "submit");
    expect(calls(shell, "createScenarioDir")).toEqual([{ dir: "auth/deep/er" }]);
    expect(shell.all("ui-form-dialog", { open: true })).toEqual([]);
    await showRows(shell);
    expect(rowKeys(shell)).toContain("dir:auth/deep/er");
  });

  it("creates a top-level folder from a right-click below the rows", async () => {
    const { shell } = await boot(options);
    await act(shell, list(shell), "contextmenu", { x: 1, y: 300, via: "mouse" });
    await act(shell, entry(shell, "New folder"), "select");
    expect(dialog(shell).props.title).toBe("New folder");
    await act(shell, shell.one("ui-text-field", { label: "Folder name" }), "submit");
    await act(shell, shell.one("ui-text-field", { label: "Folder name" }), "input", { value: "billing" });
    await act(shell, dialog(shell), "submit");
    expect(calls(shell, "createScenarioDir")).toEqual([{ dir: "billing" }]);
  });

  it("renames a folder, and the scenarios under it follow", async () => {
    const { shell } = await boot(options);
    await rightClick(shell, "dir:auth/login");
    await act(shell, entry(shell, "Rename"), "select");
    expect(dialog(shell).props.title).toBe("Rename login");
    expect(shell.one("ui-text-field", { label: "New name" }).props.value).toBe("login");
    await act(shell, shell.one("ui-text-field", { label: "New name" }), "input", { value: "signin" });
    await act(shell, dialog(shell), "submit");
    expect(calls(shell, "renameScenarioDir")).toEqual([{ dir: "auth/login", to: "auth/signin" }]);
    await showRows(shell);
    expect(rowKeys(shell)).toContain("auth/signin/sign-out");
  });

  it("closes the dialog on Cancel without calling the backend", async () => {
    const { shell } = await boot(options);
    await rightClick(shell, "dir:auth");
    await act(shell, entry(shell, "Rename"), "select");
    await act(shell, dialog(shell), "close");
    expect(shell.all("ui-form-dialog", { open: true })).toEqual([]);
    expect(calls(shell, "renameScenarioDir")).toEqual([]);
  });
});

describe("Move to folder", () => {
  it("moves a scenario to the folder typed, and keeps showing it", async () => {
    const { shell } = await boot(options);
    await rightClick(shell, "reset-password");
    await act(shell, entry(shell, "Move to folder…"), "select");
    expect(dialog(shell).props.title).toBe("Move Reset password");
    const field = shell.one("ui-combobox", { label: "To folder" });
    expect(field.props.value).toBe("");
    expect(field.props.options).toEqual(["auth", "auth/login", "empty"].map((value) => ({ value, icon: "folder" })));
    await act(shell, field, "input", { value: " /auth/login/ " });
    await act(shell, dialog(shell), "submit");
    expect(calls(shell, "moveScenario")).toEqual([{ id: "reset-password", dir: "auth/login" }]);
    expect(shell.told()).toContain("Moved 1 scenario.");
    await showRows(shell);
    expect(rowKeys(shell)).toContain("auth/login/reset-password");
    expect(shell.all("ui-page-header").some((h) => h.props.title === "Reset password")).toBe(true);
  });

  it("moves the selection to the top level with an empty answer, telling each failure", async () => {
    const { shell } = await boot(options);
    await click(shell, ["auth/sign-in", "auth/login/sign-out"]);
    await rightClick(shell, "auth/sign-in");
    await act(shell, entry(shell, "Move to folder…"), "select");
    expect(dialog(shell).props.title).toBe("Move 2 scenarios");
    shell.handlers.moveScenario = (a) => {
      if (a.id === "auth/sign-in") throw new Error("denied");
      return { id: "sign-out" };
    };
    await act(shell, shell.one("ui-combobox", { label: "To folder" }), "input", { value: "" });
    await act(shell, dialog(shell), "submit");
    expect(calls(shell, "moveScenario")).toEqual([{ id: "auth/sign-in", dir: "" }, { id: "auth/login/sign-out", dir: "" }]);
    expect(shell.told("danger")).toEqual(["Could not move Sign in: denied"]);
    expect(shell.told()).toContain("Moved 1 scenario.");
  });

  it("keeps the selected id when the backend answers no new id", async () => {
    const { shell } = await boot(options);
    shell.handlers.moveScenario = () => ({});
    await rightClick(shell, "reset-password");
    await act(shell, entry(shell, "Move to folder…"), "select");
    await act(shell, dialog(shell), "submit");
    expect(shell.all("ui-page-header").some((h) => h.props.title === "Reset password")).toBe(true);
  });
});

describe("the tree model", () => {
  const row = (id: string, dir: string): ScenarioRow => ({ ...signIn, id, dir, last: null });
  const rows = [row("a/x", "a"), row("a/b/y", "a/b"), row("z", "")];

  it("splits and joins paths", () => {
    expect(parentOf("a/b/c")).toBe("a/b");
    expect(parentOf("a")).toBe("");
    expect(lastSegment("a/b/c")).toBe("c");
    expect(lastSegment("a")).toBe("a");
    expect(joinPath("", "x")).toBe("x");
    expect(joinPath("a", "x")).toBe("a/x");
    expect(cleanDir(" /a//b\\c/ ")).toBe("a/b/c");
    expect(withParents(["b/c", "a", "b/c"])).toEqual(["a", "b", "b/c"]);
  });

  it("finds what is under a folder, and whether it is empty", () => {
    expect(underDir(rows, "a").map((r) => r.id)).toEqual(["a/x", "a/b/y"]);
    expect(underDir(rows, "a/b").map((r) => r.id)).toEqual(["a/b/y"]);
    expect(isEmptyDir("a", rows, ["a", "a/b"])).toBe(false);
    expect(isEmptyDir("q", rows, ["q"])).toBe(true);
    expect(isEmptyDir("q", rows, ["q", "q/r"])).toBe(false);
    expect(isEmptyDir("q", rows, ["q", "qq"])).toBe(true);
  });

  it("turns a selection of keys into scenario ids, each once", () => {
    expect(idsOfKeys(["z", `${DIR_KEY}a`, "a/x"], rows)).toEqual(["z", "a/x", "a/b/y"]);
    expect(idsOfKeys([`${DIR_KEY}nope`], rows)).toEqual([]);
  });

  it("draws the folders in use and, unless narrowed, the others; a closed folder hides its rows", () => {
    const keys = (collapsed: string[], narrowed: boolean, shown = rows) => treeRows(shown, ["a/b", "e"], new Set(collapsed), narrowed).map((r) => r.key);
    expect(keys([], false)).toEqual(["dir:a", "dir:a/b", "a/b/y", "a/x", "dir:e", "z"]);
    expect(keys(["a"], false)).toEqual(["dir:a", "dir:e", "z"]);
    expect(keys(["a"], true, [rows[1]!])).toEqual(["dir:a", "dir:a/b", "a/b/y"]);
  });
});

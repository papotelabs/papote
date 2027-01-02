// What the QA tab keeps (views/keptUi.ts, tab.ts, formPart.ts, promptPart.ts, ignoreDialog.ts,
// findingsPart.ts): the view is stopped (a tab switch) and started again on what it kept and its
// last address, and it is drawn as it was left; a draft goes once saved or cancelled; a kept value
// that names something gone falls back to the default.

import { afterEach, describe, expect, it, vi } from "vitest";
import { act, boot, header, rowKeys, showRows, type Options, type Rig } from "./harness.ts";
import { reset, signIn, signOut } from "./fixtures.ts";
import type { FakeShell, Node } from "./fakeShell.ts";

afterEach(() => vi.useRealTimers());

const list = (shell: FakeShell): Node => shell.one("ui-tree");
const lastQuery = (shell: FakeShell): unknown => shell.sent("navigate").at(-1)?.query;
const buttons = (shell: FakeShell, label: string) => shell.all("ui-button").filter((b) => shell.textOf(b) === label);
const field = (shell: FakeShell, label: string): Node => ["ui-text-field", "ui-text-area", "ui-combobox"].flatMap((tag) => shell.all(tag, { label }))[0]!;

/** The view is stopped, then started on what it kept and the address it left. */
async function comeBack(old: FakeShell, options: Options = {}): Promise<Rig> {
  old.post({ t: "dispose" });
  await old.settle();
  const kept = new Map(old.kept);
  const query = (lastQuery(old) ?? {}) as Record<string, string>;
  return boot({ query, ...options, prepare: (b, shell) => {
    for (const [k, v] of kept) shell.kept.set(k, v);
    options.prepare?.(b, shell);
  } });
}

describe("what is shown, in the address", () => {
  it("comes back to the scenario shown, and to the findings with the finding selected", async () => {
    const { shell } = await boot();
    await act(shell, list(shell), "activate", { key: "sign-out" });
    expect(lastQuery(shell)).toEqual({ scenario: "sign-out" });
    expect(shell.sent("navigate").at(-1)?.replace).toBeFalsy();
    const back = await comeBack(shell);
    expect(back.shell.one("ui-page-header", { title: "Sign out" })).toBeTruthy();
    expect(list(back.shell).props.selected).toEqual(["sign-out"]);

    await act(back.shell, back.shell.one("ui-button", { icon: "bug" }));
    await act(back.shell, back.shell.one("ui-table"), "select", { key: "f_3" });
    expect(lastQuery(back.shell)).toEqual({ view: "findings", finding: "f_3" });
    const again = await comeBack(back.shell);
    expect(again.shell.one("ui-table").props.selected).toBe("f_3");
    expect(again.shell.text()).toContain("Button is clipped");
  });

  it("falls back silently from a scenario that is gone, and follows the address when it moves", async () => {
    const { shell } = await boot({ query: { scenario: "gone" } });
    expect(shell.told("danger")).toEqual([]);
    expect(shell.sent("navigate").at(-1)).toMatchObject({ query: { scenario: "sign-in" }, replace: true });
    (shell as unknown as { sendContext(c: Record<string, unknown>): void }).sendContext({ tab: "qa", path: [], query: { scenario: "reset-password" } });
    await shell.settle();
    expect(shell.one("ui-page-header", { title: "Reset password" })).toBeTruthy();
    (shell as unknown as { sendContext(c: Record<string, unknown>): void }).sendContext({ tab: "qa", path: [], query: { view: "findings" } });
    await shell.settle();
    expect(shell.all("ui-table")).toHaveLength(1);
  });
});

describe("the lasting choices", () => {
  it("keeps the ticked rows, the filter text, the tag chips and the findings' filters", async () => {
    const { shell } = await boot({ scenarios: [signIn, signOut, reset] });
    await act(shell, list(shell), "select", { selected: ["sign-in", "sign-out"], via: "click", mods: { ctrl: true } });
    await act(shell, shell.one("ui-text-field", { label: "Filter" }), "input", { value: "sign" });
    await act(shell, shell.one("ui-chip", { label: "auth" }));
    await act(shell, shell.one("ui-button", { icon: "bug" }));
    await act(shell, shell.one("ui-switch"), "change", { checked: true });
    await act(shell, shell.one("ui-select"), "change", { value: "new" });
    await act(shell, list(shell), "select", { selected: ["sign-in", "sign-out"], via: "click", mods: { ctrl: true } });
    expect(shell.kept.get("list.picked")).toEqual(["sign-in", "sign-out"]);

    const { shell: next } = await comeBack(shell);
    expect(list(next).props.selected).toEqual(["sign-in", "sign-out"]);
    expect(next.one("ui-page-header", { title: "2 scenarios selected" })).toBeTruthy();
    expect(next.one("ui-text-field", { label: "Filter" }).props.value).toBe("sign");
    expect(next.one("ui-chip", { label: "auth" }).props.selected).toBe(true);
    await act(next, next.one("ui-button", { icon: "bug" }));
    expect(next.one("ui-switch").props.checked).toBe(true);
    expect(next.one("ui-select").props.value).toBe("new");
  });

  it("keeps the folders closed, and forgets one that is gone", async () => {
    const options = { scenarios: [{ ...signIn, id: "auth/sign-in", dir: "auth" }, reset], runs: [], findings: [] };
    const { shell } = await boot({ ...options, prepare: (_b, sh) => { sh.kept.set("tree.collapsed", ["gone"]); } });
    expect(shell.kept.has("tree.collapsed")).toBe(false);
    await act(shell, list(shell), "toggle", { key: "dir:auth", expanded: false });
    const { shell: next } = await comeBack(shell, options);
    await showRows(next);
    expect(rowKeys(next)).toEqual(["dir:auth", "reset-password"]);
  });

  it("draws with the defaults when what is kept cannot be read", async () => {
    const { shell } = await boot({ prepare: (_b, sh) => { sh.keptReadFails = true; sh.kept.set("list.filterText", "zzz"); } });
    expect(shell.one("ui-text-field", { label: "Filter" }).props.value).toBe("");
    expect(rowKeys(shell)).toHaveLength(3);
  });

  it("puts a keep on the splitter, the list, the centre's scroll and the findings table", async () => {
    const { shell } = await boot();
    expect(shell.one("ui-splitter").props.keep).toBe("main");
    expect(list(shell).props.keep).toBe("scenarios");
    expect(shell.all("ui-scroll", { keep: "centre" })).toHaveLength(1);
    await act(shell, shell.one("ui-button", { icon: "bug" }));
    expect(shell.one("ui-table").props.keep).toBe("findings.table");
  });
});

describe("the drafts", () => {
  it("opens the New scenario form again with what was typed, and forgets it once cancelled", async () => {
    const { shell } = await boot();
    await act(shell, header(shell).newScenario);
    await act(shell, field(shell, "Name"), "input", { value: "Half typed" });
    await act(shell, field(shell, "Goal"), "input", { value: "A goal" });
    const { shell: next } = await comeBack(shell);
    expect(field(next, "Name").props.value).toBe("Half typed");
    expect(field(next, "Goal").props.value).toBe("A goal");
    await act(next, next.byText("ui-button", "Cancel"));
    expect(next.kept.has("form.draft")).toBe(false);
    expect(next.all("ui-text-field", { label: "Name" })).toEqual([]);
  });

  it("forgets the form once saved, and an Edit form whose scenario is gone", async () => {
    const { shell } = await boot();
    await act(shell, buttons(shell, "Edit")[0]!);
    await act(shell, field(shell, "Goal"), "input", { value: "Changed" });
    const { shell: next } = await comeBack(shell);
    expect(field(next, "Goal").props.value).toBe("Changed");
    await act(next, next.byText("ui-button", "Save"));
    expect(next.calls.find((c) => c.handler === "saveScenario")?.args).toMatchObject({ id: "sign-in", goal: "Changed" });
    expect(next.kept.has("form.draft")).toBe(false);

    const values = { name: "X", dir: "", script: "dev", tags: "", goal: "", steps: "", expected: "" };
    const { shell: gone } = await boot({ prepare: (_b, sh) => { sh.kept.set("form.draft", { editing: "gone", values }); } });
    expect(gone.all("ui-text-field", { label: "Name" })).toEqual([]);
    expect(gone.kept.has("form.draft")).toBe(false);
  });

  it("opens the New folder prompt again with what was typed, and forgets it once cancelled", async () => {
    const { shell } = await boot();
    await act(shell, list(shell), "contextmenu", { x: 1, y: 300, via: "mouse" });
    await act(shell, shell.one("ui-menu-item", { label: "New folder" }), "select");
    await act(shell, field(shell, "Folder name"), "input", { value: "docs" });
    const { shell: next } = await comeBack(shell);
    const dialog = next.one("ui-form-dialog", { open: true });
    expect(field(next, "Folder name").props.value).toBe("docs");
    await act(next, dialog, "close");
    expect(next.kept.has("prompt.draft")).toBe(false);
    expect(next.all("ui-form-dialog", { open: true })).toEqual([]);
  });

  it("drops a Move prompt whose scenarios are gone", async () => {
    const { shell } = await boot({ prepare: (_b, sh) => { sh.kept.set("prompt.draft", { kind: "move", ids: ["gone"], value: "x" }); } });
    expect(shell.all("ui-form-dialog", { open: true })).toEqual([]);
    expect(shell.kept.has("prompt.draft")).toBe(false);
  });

  it("opens the Ignore dialog again with the reason typed, and forgets it once closed", async () => {
    const { shell } = await boot();
    await act(shell, buttons(shell, "Ignore")[0]!);
    await act(shell, field(shell, "Reason"), "input", { value: "Not ours" });
    const { shell: next } = await comeBack(shell);
    const dialog = next.one("ui-form-dialog", { open: true });
    expect(next.textOf(dialog)).toContain("Save does nothing");
    expect(field(next, "Reason").props.value).toBe("Not ours");
    await act(next, dialog, "close");
    expect(next.kept.has("ignore.draft")).toBe(false);
  });
});

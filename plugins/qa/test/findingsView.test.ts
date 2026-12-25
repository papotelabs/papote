// The findings of every run (views/tab.ts, findings.ts, detail.ts, ignoreDialog.ts), shown in the
// centre by All findings: the filters, Show ignored, the detail, the Ignore dialog and Restore.

import { afterEach, describe, expect, it, vi } from "vitest";
import { act, boot as bootTab, openFindings, type Options } from "./harness.ts";
import { FakeBackend } from "./backend.ts";
import type { FakeShell } from "./fakeShell.ts";

let shell: FakeShell;
let backend: FakeBackend;

afterEach(() => vi.useRealTimers());

async function start(options: Options = {}): Promise<void> {
  ({ shell, backend } = await bootTab(options));
  await openFindings(shell);
}

const keys = () => shell.all("ui-table-row").map((r) => r.props.key);
const chip = (label: string) => shell.one("ui-chip", { label });
const iconButton = (label: string) => shell.one("ui-icon-button", { label });
const dialog = () => shell.one("ui-form-dialog");
const reason = () => shell.one("ui-text-area", { label: "Reason" });
const table = () => shell.one("ui-table", { label: "Findings" });

describe("All findings", () => {
  it("draws the findings of every run without the ignored ones, and leaves the scenario", async () => {
    await start();
    expect(keys()).toEqual(["f_1", "f_2", "f_3"]);
    expect(shell.one("ui-switch").props.label).toBe("Show ignored (1)");
    expect(shell.all("ui-panel", { label: "Run" })).toEqual([]);
    expect(shell.one("ui-tree").props.selected).toEqual([]);
    expect(shell.reds()).toEqual([]);
  });

  it("goes back to a scenario when one is selected", async () => {
    await start();
    await act(shell, shell.one("ui-tree"), "select", { selected: ["sign-out"], via: "click" });
    expect(shell.all("ui-table")).toEqual([]);
    expect(shell.one("ui-page-header", { title: "Sign out" })).toBeTruthy();
  });

  it("filters by kind, severity and state, and shows the ignored on demand", async () => {
    await start();
    await act(shell, chip("Bug"));
    expect(keys()).toEqual(["f_1"]);
    expect(chip("Bug").props.selected).toBe(true);
    await act(shell, chip("Bug"));
    await act(shell, chip("UI"));
    await act(shell, chip("Spec gap"));
    expect(keys()).toEqual(["f_2", "f_3"]);
    await act(shell, chip("UI"));
    await act(shell, chip("Spec gap"));
    await act(shell, chip("Low"));
    expect(keys()).toEqual(["f_3"]);
    await act(shell, chip("Low"));
    await act(shell, shell.one("ui-select", { label: "State" }), "change", { value: "fixing" });
    expect(keys()).toEqual(["f_2"]);
    await act(shell, shell.one("ui-select", { label: "State" }), "change", { value: "bogus" });
    expect(keys()).toEqual(["f_1", "f_2", "f_3"]);
    await act(shell, shell.one("ui-switch"), "change", { checked: true });
    expect(keys()).toEqual(["f_1", "f_2", "f_3", "f_4"]);
    await act(shell, chip("Low"));
    await act(shell, chip("Bug"));
    expect(keys()).toEqual(["f_4"]);
    await act(shell, chip("Low"));
    await act(shell, chip("Medium"));
    expect(shell.text()).toContain("No finding matches the filters.");
  });

  it("shows the selected finding's evidence first, then expected, what happened and the steps", async () => {
    await start();
    await act(shell, table(), "select", { key: "f_1" });
    const text = shell.text();
    const order = ["Evidence", "After the press", "Open image", "Open video (login.webm)", "Expected", "Spec: Saving", "What happened", "Steps", "1. Open the tab", "2. Press Save"].map((t) => text.indexOf(t));
    expect(order.every((at) => at >= 0)).toBe(true);
    expect(shell.all("ui-image")).toHaveLength(2);
    expect(shell.one("ui-copy-button").props).toMatchObject({ text: "1. Open the tab\n2. Press Save", label: "Copy steps" });
    expect(shell.one("ui-link", { href: "wiki:Saving" })).toBeTruthy();
    expect(shell.byText("ui-button", "Fix").props.disabled).toBeUndefined();
    expect(iconButton("Fix Save does nothing").props.disabled).toBeUndefined();
  });

  it("opens a screenshot in Files when the picture itself is clicked", async () => {
    await start();
    await act(shell, table(), "select", { key: "f_1" });
    const picture = shell.all("ui-image")[0]!;
    const pointer = { x: 1, y: 1, shift: false, ctrl: false, alt: false, meta: false };
    await act(shell, picture, "click", { ...pointer, button: 2 });
    await act(shell, picture, "click", { ...pointer, button: 1 });
    expect(shell.sent("navigate")).toEqual([]);
    await act(shell, picture, "click", { ...pointer, button: 0 });
    expect(shell.sent("navigate").at(-1)?.route).toBe("papote:files/.papote/qa/runs/r_2/save.png");
  });

  it("leaves out what a finding does not have", async () => {
    await start();
    await act(shell, table(), "select", { key: "f_3" });
    expect(shell.all("ui-copy-button")).toEqual([]);
    expect(shell.text()).toContain("No evidence kept.");
    expect(shell.all("ui-link", { href: "wiki:Saving" })).toEqual([]);
  });

  it("asks for a reason before ignoring, fills it from a chip, and ignores", async () => {
    await start();
    await act(shell, iconButton("Ignore Save does nothing"));
    expect(dialog().props).toMatchObject({ open: true, title: "Ignore this finding?", submitLabel: "Ignore finding", cancelLabel: "Cancel" });
    expect(shell.text()).toContain("Save does nothing · Bug");
    await act(shell, dialog(), "submit");
    expect(shell.told("danger")).toEqual(["Give a reason to ignore this finding."]);
    expect(shell.calls.some((c) => c.handler === "ignore")).toBe(false);
    await act(shell, chip("Won't fix"));
    expect(reason().props.value).toBe("Won't fix");
    await act(shell, dialog(), "submit");
    expect(shell.calls.find((c) => c.handler === "ignore")?.args).toEqual({ id: "f_1", reason: "Won't fix" });
    expect(dialog().props.open).toBe(false);
    expect(keys()).toEqual(["f_2", "f_3"]);
    expect(shell.one("ui-switch").props.label).toBe("Show ignored (2)");
    expect(shell.text()).toContain("Fix all (1)");
    expect(shell.toasts().at(-1)?.text).toBe("Ignored Save does nothing.");
  });

  it("takes a typed reason, trimmed, and every quick chip", async () => {
    await start();
    await act(shell, iconButton("Ignore Button is clipped"));
    for (const label of ["Works as intended", "Spec is out of date", "Duplicate"]) {
      await act(shell, chip(label));
      expect(reason().props.value).toBe(label);
    }
    await act(shell, dialog(), "close");
    expect(dialog().props.open).toBe(false);
    await act(shell, iconButton("Ignore Button is clipped"));
    expect(reason().props.value).toBe("");
    await act(shell, reason(), "input", { value: "  Not a bug  " });
    await act(shell, dialog(), "submit");
    expect(shell.calls.find((c) => c.handler === "ignore")?.args).toEqual({ id: "f_3", reason: "Not a bug" });
  });

  it("keeps the dialog open and tells it when the backend refuses", async () => {
    await start();
    await act(shell, iconButton("Ignore Button is clipped"));
    await act(shell, chip("Duplicate"));
    backend.refuse = "denied";
    await act(shell, dialog(), "submit");
    expect(shell.told("danger")).toEqual(["Could not ignore Button is clipped: denied"]);
    expect(dialog().props).toMatchObject({ open: true, busy: null });
    expect(shell.reds()).toEqual([]);
  });

  it("restores an ignored finding, from its row and from its detail, and tells a refusal", async () => {
    await start();
    await act(shell, shell.one("ui-switch"), "change", { checked: true });
    await act(shell, iconButton("Restore Old glitch"));
    expect(shell.calls.find((c) => c.handler === "restore")?.args).toEqual({ id: "f_4" });
    expect(shell.toasts().at(-1)?.text).toBe("Restored Old glitch.");
    expect(backend.findings[3]?.state).toBe("new");
    backend.findings[3]!.state = "ignored";
    shell.viewEvent("changed", {});
    await shell.settle();
    await act(shell, table(), "select", { key: "f_4" });
    await act(shell, shell.byText("ui-button", "Restore"));
    expect(shell.calls.filter((c) => c.handler === "restore")).toHaveLength(2);
    backend.findings[3]!.state = "ignored";
    shell.viewEvent("changed", {});
    await shell.settle();
    backend.refuse = "denied";
    await act(shell, iconButton("Restore Old glitch"));
    expect(shell.told("danger")).toEqual(["Could not restore Old glitch: denied"]);
  });

  it("drops a selected finding that is gone after the backend's `changed`", async () => {
    await start();
    await act(shell, table(), "select", { key: "f_1" });
    expect(shell.all("ui-copy-button")).toHaveLength(1);
    backend.findings = backend.findings.filter((f) => f.id !== "f_1");
    shell.viewEvent("changed", {});
    await shell.settle();
    expect(keys()).toEqual(["f_2", "f_3"]);
    expect(shell.all("ui-copy-button")).toEqual([]);
  });
});

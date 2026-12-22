// The QA tab (views/tab.ts) against a stand-in shell and backend: what it draws from the runs and
// findings, the filters, Show ignored, the detail, the Ignore dialog, Restore, and the redraw on
// the backend's `changed`. What it does when a read fails: test/failures.test.ts.

import { afterEach, describe, expect, it, vi } from "vitest";
import { FakeBackend } from "./backend.ts";
import { FakeShell, type Node } from "./fakeShell.ts";
import { bug, hidden, lastRun, oldRun, runningRun, spec, ui } from "./fixtures.ts";

let shell: FakeShell;
let backend: FakeBackend;

afterEach(() => vi.useRealTimers());

async function start(runs = [lastRun, oldRun], findings = [bug, spec, ui, hidden], prepare: (b: FakeBackend) => void = () => undefined): Promise<void> {
  backend = new FakeBackend(runs, findings);
  prepare(backend);
  shell = new FakeShell(backend.handlers());
  backend.shell = shell;
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init("shell.tab", { tab: "qa", path: [], query: {} });
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function act(node: Node, name = "press", payload: unknown = null): Promise<void> {
  shell.event(node, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

const keys = () => shell.all("ui-table-row").map((r) => r.props.key);
const chip = (label: string) => shell.one("ui-chip", { label });
const iconButton = (label: string) => shell.one("ui-icon-button", { label });
const dialog = () => shell.one("ui-form-dialog");
const reason = () => shell.one("ui-text-area", { label: "Reason" });

describe("the QA tab", () => {
  it("draws the header, the last run, the findings without the ignored ones, and the past runs", async () => {
    await start();
    expect(shell.one("ui-page-header").props).toMatchObject({ title: "QA", meta: "dev" });
    const [run, fix] = shell.all("ui-button");
    expect(run?.props).toMatchObject({ disabled: false });
    expect(fix?.props).toMatchObject({ disabled: false });
    expect(shell.text()).toContain("Run QA");
    expect(shell.text()).toContain("Fix all (2)");
    expect(shell.text()).not.toContain("come with the QA agent");
    expect(shell.text()).toContain("· 12 commits since a1b2c3d");
    expect(shell.all("ui-time", { at: lastRun.startedAt }).length).toBeGreaterThan(0);
    // The findings table, then the past runs table.
    expect(keys()).toEqual(["f_1", "f_2", "f_3", "r_2", "r_1"]);
    expect(shell.text()).toContain("web × 2");
    expect(shell.text()).toContain("$1.23");
    expect(shell.one("ui-switch").props.label).toBe("Show ignored (1)");
    expect(shell.all("ui-empty")).toEqual([]);
    expect(shell.reds()).toEqual([]);
    expect(shell.toasts()).toEqual([]);
  });

  it("shows an empty state before the first run", async () => {
    await start([], []);
    expect(shell.one("ui-empty").props).toMatchObject({ title: "No QA run yet" });
    expect(shell.all("ui-table")).toEqual([]);
  });

  it("shows the panel of a run under way", async () => {
    // Its elapsed time is kept by an interval: faked, so none outlives the test.
    vi.useFakeTimers({ toFake: ["setInterval", "clearInterval"] });
    await start([], [], (b) => { b.running = runningRun; });
    expect(shell.one("ui-panel").props).toMatchObject({ label: "QA is running" });
    expect(shell.text()).toContain("Running");
    expect(shell.text()).toContain("Stop run");
    expect(shell.text()).toContain("$0.45");
    expect(shell.one("ui-page-header").props.meta).toBe("feature");
    expect(shell.all("ui-empty")).toEqual([]);
  });

  it("filters by kind, severity and state, and shows the ignored on demand", async () => {
    await start();
    await act(chip("Bug"));
    expect(keys().slice(0, 1)).toEqual(["f_1"]);
    expect(chip("Bug").props.selected).toBe(true);
    await act(chip("Bug"));
    await act(chip("UI"));
    await act(chip("Spec gap"));
    expect(keys().slice(0, 2)).toEqual(["f_2", "f_3"]);
    await act(chip("UI"));
    await act(chip("Spec gap"));
    await act(chip("Low"));
    expect(keys().slice(0, 1)).toEqual(["f_3"]);
    await act(chip("Low"));
    await act(shell.one("ui-select", { label: "State" }), "change", { value: "fixing" });
    expect(keys().slice(0, 1)).toEqual(["f_2"]);
    await act(shell.one("ui-select", { label: "State" }), "change", { value: "bogus" });
    expect(keys().slice(0, 3)).toEqual(["f_1", "f_2", "f_3"]);
    await act(shell.one("ui-switch"), "change", { checked: true });
    expect(keys().slice(0, 4)).toEqual(["f_1", "f_2", "f_3", "f_4"]);
    await act(chip("Low"));
    await act(chip("Bug"));
    expect(keys().slice(0, 1)).toEqual(["f_4"]);
    await act(chip("Low"));
    await act(chip("Medium"));
    expect(shell.text()).toContain("No finding matches the filters.");
  });

  it("shows a finding being fixed with a link to its conversation, in the row and the detail", async () => {
    await start();
    const link = () => shell.all("ui-link", { href: "papote:?c=c_9" });
    expect(link()).toHaveLength(1);
    await act(shell.one("ui-table", { label: "Findings" }), "select", { key: "f_2" });
    expect(link()).toHaveLength(2);
    expect(shell.text()).toContain("Fixing in:");
    expect(shell.text()).toContain("Add undo");
  });

  it("shows the selected finding's evidence first, then expected, what happened and the steps", async () => {
    await start();
    await act(shell.one("ui-table", { label: "Findings" }), "select", { key: "f_1" });
    const text = shell.text();
    const order = ["Evidence", "Screenshot", "After the press", "shots/save.png", "Expected", "Spec: Saving", "What happened", "Steps", "1. Open the tab", "2. Press Save"].map((t) => text.indexOf(t));
    expect(order.every((at) => at >= 0)).toBe(true);
    expect([...order].sort((a, b) => a - b)).toEqual(order);
    expect(shell.one("ui-code-block").props).toMatchObject({ text: "TypeError: x is undefined" });
    expect(shell.one("ui-copy-button").props).toMatchObject({ text: "1. Open the tab\n2. Press Save", label: "Copy steps" });
    expect(shell.one("ui-link", { href: "wiki:Saving" })).toBeTruthy();
    // A new finding has Fix, in the detail and the row; one being fixed has Mark fixed instead.
    expect(shell.byText("ui-button", "Fix").props.disabled).toBeUndefined();
    expect(iconButton("Fix Save does nothing").props.disabled).toBeUndefined();
    expect(shell.all("ui-icon-button", { label: "Fix Spec lacks undo" })).toEqual([]);
  });

  it("leaves out what a finding does not have", async () => {
    await start();
    await act(shell.one("ui-table", { label: "Findings" }), "select", { key: "f_3" });
    expect(shell.all("ui-copy-button")).toEqual([]);
    expect(shell.text()).toContain("No evidence kept.");
    expect(shell.all("ui-link", { href: "wiki:Saving" })).toEqual([]);
  });

  it("asks for a reason before ignoring, fills it from a chip, and ignores", async () => {
    await start();
    await act(iconButton("Ignore Save does nothing"));
    expect(dialog().props).toMatchObject({ open: true, title: "Ignore this finding?", submitLabel: "Ignore finding", cancelLabel: "Cancel" });
    expect(shell.text()).toContain("Save does nothing · Bug");
    expect(shell.text()).toContain("Later QA runs will not report it again. It stays under Show ignored, where it can be restored.");
    await act(dialog(), "submit");
    expect(shell.told("danger")).toEqual(["Give a reason to ignore this finding."]);
    expect(shell.calls.some((c) => c.handler === "ignore")).toBe(false);
    expect(dialog().props.open).toBe(true);
    await act(chip("Won't fix"));
    expect(reason().props.value).toBe("Won't fix");
    await act(dialog(), "submit");
    expect(shell.calls.find((c) => c.handler === "ignore")?.args).toEqual({ id: "f_1", reason: "Won't fix" });
    expect(dialog().props.open).toBe(false);
    // The backend's `changed` redrew: the finding is hidden, the count grew.
    expect(keys().slice(0, 2)).toEqual(["f_2", "f_3"]);
    expect(shell.one("ui-switch").props.label).toBe("Show ignored (2)");
    expect(shell.text()).toContain("Fix all (1)");
    expect(shell.toasts().at(-1)?.text).toBe("Ignored Save does nothing.");
  });

  it("takes a typed reason, trimmed, and every quick chip", async () => {
    await start();
    await act(iconButton("Ignore Button is clipped"));
    for (const label of ["Works as intended", "Spec is out of date", "Duplicate"]) {
      await act(chip(label));
      expect(reason().props.value).toBe(label);
    }
    await act(reason(), "input", { value: "  Not a bug  " });
    await act(dialog(), "close");
    expect(dialog().props.open).toBe(false);
    await act(iconButton("Ignore Button is clipped"));
    expect(reason().props.value).toBe("");
    await act(reason(), "input", { value: "  Not a bug  " });
    await act(dialog(), "submit");
    expect(shell.calls.find((c) => c.handler === "ignore")?.args).toEqual({ id: "f_3", reason: "Not a bug" });
  });

  it("keeps the dialog open and tells it when the backend refuses", async () => {
    await start();
    await act(iconButton("Ignore Button is clipped"));
    await act(chip("Duplicate"));
    backend.refuse = "denied";
    await act(dialog(), "submit");
    expect(shell.told("danger")).toEqual(["Could not ignore Button is clipped: denied"]);
    expect(dialog().props).toMatchObject({ open: true, busy: null });
    expect(shell.reds()).toEqual([]);
  });

  it("restores an ignored finding, from its row and from its detail", async () => {
    await start();
    await act(shell.one("ui-switch"), "change", { checked: true });
    await act(iconButton("Restore Old glitch"));
    expect(shell.calls.find((c) => c.handler === "restore")?.args).toEqual({ id: "f_4" });
    expect(shell.toasts().at(-1)?.text).toBe("Restored Old glitch.");
    expect(backend.findings.find((f) => f.id === "f_4")?.state).toBe("new");
    backend.findings[3]!.state = "ignored";
    shell.viewEvent("changed", {});
    await shell.settle();
    await act(shell.one("ui-table", { label: "Findings" }), "select", { key: "f_4" });
    // No Fix on an ignored finding: only the header's Fix all.
    expect(shell.all("ui-button", { icon: "wrench" })).toHaveLength(1);
    await act(shell.byText("ui-button", "Restore"));
    expect(shell.calls.filter((c) => c.handler === "restore")).toHaveLength(2);
  });

  it("tells a restore the backend refuses", async () => {
    await start();
    await act(shell.one("ui-switch"), "change", { checked: true });
    backend.refuse = "denied";
    await act(iconButton("Restore Old glitch"));
    expect(shell.told("danger")).toEqual(["Could not restore Old glitch: denied"]);
  });

  it("draws again on the backend's `changed`, with no polling, and drops a selection that is gone", async () => {
    await start();
    await act(shell.one("ui-table", { label: "Findings" }), "select", { key: "f_1" });
    const reads = () => shell.calls.filter((c) => c.handler === "findings").length;
    expect(reads()).toBe(1);
    backend.findings = backend.findings.filter((f) => f.id !== "f_1");
    shell.viewEvent("changed", {});
    await shell.settle();
    expect(reads()).toBe(2);
    expect(keys().slice(0, 2)).toEqual(["f_2", "f_3"]);
    expect(shell.all("ui-copy-button")).toEqual([]);
  });

  it("builds the page again in another language, with what it read", async () => {
    await start();
    shell.init("shell.tab", { tab: "qa", path: [], query: {} }, "regular", "fr");
    await shell.settle();
    expect(shell.refused).toEqual([]);
    expect(keys()).toEqual(["f_1", "f_2", "f_3", "r_2", "r_1"]);
  });
});

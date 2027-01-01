// What the ComfyUI tab keeps of itself (views/kept.ts): the Change folder dialog and an Agent
// workflows dialog with what was typed, back after the view is stopped (a tab switch) and started
// again, gone once saved or cancelled; and the image shown among a run's, in the address.

import { describe, expect, it, vi } from "vitest";
// The views first: they install a shell, which kept.ts's `keptState()` needs as it loads.
import "./loadViews.ts";
import { keptDialogOf, readKeptDialog } from "../views/kept.ts";
import { FakeShell, retire, type Handler } from "./fakeShell.ts";
import { DOWN, UP, custom, image, job, list } from "./fixtures.ts";

let shell: FakeShell;
let last: FakeShell | undefined;

async function start(handlers: Record<string, Handler>, path: string[] = [], kept: ReadonlyMap<string, unknown> = new Map()) {
  await retire(last);
  shell = last = new FakeShell(handlers);
  for (const [k, v] of kept) shell.kept.set(k, v);
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init("shell.tab", { tab: "comfyui", path, query: {} });
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** Stops the view as the shell does on a tab switch (it writes what waits), and answers its store. */
async function leave(): Promise<Map<string, unknown>> {
  shell.post({ t: "dispose" });
  await shell.settle();
  return new Map(shell.kept);
}

const dialog = () => shell.one("ui-form-dialog");
const typeIn = (label: string, value: string, tag = "ui-text-field") => { shell.event(shell.one(tag, { label }), "input", { value }); };
const pressKey = async (label: string, key: string) => {
  shell.event(shell.find(label === "" ? "ui-page-toolbar" : "ui-toolbar", (n) => label === "" || n.props.label === label), "press", { key });
  await shell.settle();
};

describe("the Change folder dialog, kept", () => {
  it("comes back with the path typed, and goes once cancelled or saved", async () => {
    const handlers = { "state.read": () => DOWN, "config.set": () => ({}) };
    await start(handlers);
    shell.event(shell.byText("ui-button", "Change folder"), "press");
    await shell.settle();
    shell.event(shell.one("ui-text-field"), "input", { value: "D:\\Comf" });
    const kept = await leave();
    expect(kept.get("tab.folder")).toBe("D:\\Comf");
    await start(handlers, [], kept);
    expect(shell.one("ui-text-field").props.value).toBe("D:\\Comf");
    expect(shell.calls.filter((c) => c.handler === "config.set")).toEqual([]);
    shell.event(dialog(), "close", {});
    await shell.settle();
    expect(shell.kept.has("tab.folder")).toBe(false);
    await start(handlers, [], kept);
    shell.event(dialog(), "submit");
    await shell.settle();
    expect(shell.kept.has("tab.folder")).toBe(false);
  });
});

describe("an Agent workflows dialog, kept", () => {
  it("comes back as Add workflow with what was typed, and goes once cancelled", async () => {
    const handlers = { "state.read": () => UP, "workflows.list": () => list() };
    await start(handlers, ["workflows"]);
    await pressKey("", "add");
    typeIn("Name", "Flux portrait");
    typeIn("The workflow in API format", "{\"3\":{}}", "ui-text-area");
    const kept = await leave();
    await start(handlers, ["workflows"], kept);
    expect(dialog().props.title).toBe("Add a workflow");
    expect(shell.one("ui-text-field", { label: "Name" }).props.value).toBe("Flux portrait");
    expect(shell.one("ui-text-field", { label: "Id agents call it by" }).props.value).toBe("flux-portrait");
    expect(shell.one("ui-text-area", { label: "The workflow in API format" }).props.value).toBe("{\"3\":{}}");
    expect(shell.calls.filter((c) => c.handler === "workflows.add")).toEqual([]);
    shell.event(dialog(), "close");
    await shell.settle();
    expect(shell.kept.has("workflows.dialog")).toBe(false);
  });

  it("brings Edit back on its workflow, and drops it silently when the workflow is gone", async () => {
    const kept = new Map<string, unknown>([["workflows.dialog", { kind: "edit", wf: "sdxl", name: "SDXL 2", description: "", defaults: { width: "512", seed: "" } }]]);
    await start({ "state.read": () => UP, "workflows.list": () => list() }, ["workflows"], kept);
    expect(shell.one("ui-text-field", { label: "Name" }).props.value).toBe("SDXL 2");
    expect(shell.one("ui-text-field", { label: "Default: width" }).props.value).toBe("512");
    await start({ "state.read": () => UP, "workflows.list": () => list([custom({ id: "other" })]) }, ["workflows"], kept);
    expect(shell.all("ui-form-dialog")).toHaveLength(0);
    await vi.waitFor(() => { expect(shell.kept.has("workflows.dialog")).toBe(false); });
  });

  it("never keeps Remove, a confirmation, and reads only a dialog shaped as kept", () => {
    const wf = { ...custom(), inputs: [] } as unknown as Parameters<typeof keptDialogOf>[0] extends { wf: infer W } ? W : never;
    expect(keptDialogOf({ kind: "remove", wf })).toBeNull();
    expect(keptDialogOf({ kind: "replace", wf, text: "x".repeat(20_000), source: "" })).toEqual({ kind: "replace", wf: "sdxl", text: "", source: "" });
    expect(readKeptDialog({ kind: "remove", wf: "sdxl" })).toBeUndefined();
    expect(readKeptDialog({ kind: "input", wf: "", pick: "", name: "" })).toBeUndefined();
    expect(readKeptDialog({ kind: "edit", wf: "sdxl", name: "n", description: "", defaults: { a: 5 } })).toBeUndefined();
    expect(readKeptDialog({ kind: "add", text: "", name: "n", id: "n", idTouched: "no", description: "", source: "" })).toBeUndefined();
  });
});

describe("the image page", () => {
  it("puts the image shown among a run's in the address, and shows the one the address names", async () => {
    const two = job({ images: [image(), image({ id: "rabc1234-2" })] });
    await start({ "state.read": () => UP, "job.get": () => two }, ["image", "rabc1234", "2"]);
    expect(shell.one("ui-image").props.args).toEqual({ id: "rabc1234-2" });
    expect(shell.one("ui-image").props.keep).toBe("zoom:rabc1234-2");
    shell.event(shell.one("ui-icon-button", { label: "Previous image" }), "press");
    await shell.settle();
    expect(shell.sent("navigate").at(-1)).toMatchObject({ path: ["image", "rabc1234", "1"], replace: true });
    shell.context({ tab: "comfyui", path: ["image", "rabc1234", "2"], query: {} });
    await shell.settle();
    expect(shell.one("ui-image").props.args).toEqual({ id: "rabc1234-2" });
    expect(shell.calls.filter((c) => c.handler === "job.get")).toHaveLength(1);
  });
});

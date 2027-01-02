// The Agent workflows screen against a stand-in shell and backend.

import { describe, expect, it, vi } from "vitest";
import { FakeShell, retire, type Handler } from "./fakeShell.ts";
import { UP, custom, job, list, workflow } from "./fixtures.ts";
import "./loadViews.ts";

let shell: FakeShell;
let last: FakeShell | undefined;

async function start(handlers: Record<string, Handler>) {
  await retire(last);
  shell = last = new FakeShell({ "state.read": () => UP, ...handlers });
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init("shell.tab", { tab: "comfyui", path: ["workflows"], query: {} });
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

const calls = (name: string) => shell.calls.filter((c) => c.handler === name);
const toolbarOf = (name: string) => shell.find("ui-toolbar", (n) => n.props.label === name);
const pressKey = async (node: ReturnType<typeof toolbarOf>, key: string) => {
  shell.event(node, "press", { key });
  await shell.settle();
};
const dialog = () => shell.one("ui-form-dialog");
const typeIn = (label: string, value: string, tag = "ui-text-field") => shell.event(shell.one(tag, { label }), "input", { value });

describe("the Agent workflows screen", () => {
  it("lists each workflow with its switch, inputs, what it keeps, what ComfyUI lacks and its last test", async () => {
    await start({ "workflows.list": () => list([workflow(), custom({ problems: ["The model sdxl.safetensors (CheckpointLoaderSimple) is not in ComfyUI's models folder."], lastTest: { at: 1, ok: false, message: "oom" } })]) });
    expect(shell.all("ui-card").map((c) => c.props.title)).toEqual(["Z-Image Turbo · text to image", "SDXL"]);
    expect(shell.all("ui-card")[0]?.props.subtitle).toBe("z-image-turbo · Built in");
    expect(shell.all("ui-switch").map((n) => n.props.checked)).toEqual([true, true]);
    expect(shell.one("ui-callout").props).toMatchObject({ tone: "warning", title: "ComfyUI lacks what this workflow needs" });
    const t = shell.text();
    expect(t).toContain("Kept as saved: cfg 1, steps 8");
    expect(t).toContain("Not tested");
    expect(t).toContain("Failed: oom");
    expect(t).toContain("random");
    // The built-in one is only tested; the others can be changed too.
    expect((toolbarOf("Z-Image Turbo · text to image").props.items as { key: string }[]).map((i) => i.key)).toEqual(["test"]);
    expect((toolbarOf("SDXL").props.items as { key: string }[]).map((i) => i.key)).toEqual(["test", "edit", "input", "replace", "remove"]);
  });

  it("turns a workflow off, and says when ComfyUI is not there to check it", async () => {
    await start({ "workflows.list": () => list([workflow({ problems: null })], { comfyUp: false }), "workflows.update": (a) => list([workflow({ enabled: a.enabled, problems: null })]) });
    expect(shell.text()).toContain("Start ComfyUI to check the models and nodes this workflow needs.");
    expect((toolbarOf("Z-Image Turbo · text to image").props.items as { disabled?: boolean }[])[0]?.disabled).toBe(true);
    shell.event(shell.one("ui-switch"), "change", { checked: false });
    await shell.settle();
    expect(calls("workflows.update")[0]?.args).toEqual({ id: "z-image-turbo", enabled: false });
    expect(shell.one("ui-switch").props.checked).toBe(false);
  });

  it("adds a workflow: the id follows the name, and a refusal stays in the dialog", async () => {
    let refuse = true;
    await start({
      "workflows.list": () => list(),
      "workflows.add": () => { if (refuse) throw new Error("This workflow was saved for the ComfyUI editor, not in API format."); return list([workflow(), custom(), custom({ id: "flux-portrait", name: "Flux portrait" })]); },
    });
    shell.event(shell.find("ui-page-toolbar"), "press", { key: "add" });
    await shell.settle();
    expect(dialog().props.title).toBe("Add a workflow");
    shell.event(dialog(), "submit");
    await shell.settle();
    expect(dialog().props.error).toBe("Give it a name, an id and the workflow's text.");
    const name = shell.one("ui-text-field", { label: "Name" }).id;
    typeIn("Name", "Flux Portrait");
    await shell.settle();
    expect(shell.one("ui-text-field", { label: "Id agents call it by" }).props.value).toBe("flux-portrait");
    // The id is set in place: the field being typed in is never built again (it would lose the caret).
    expect(shell.one("ui-text-field", { label: "Name" }).id).toBe(name);
    typeIn("The workflow in API format", "{\"nodes\":[],\"links\":[]}", "ui-text-area");
    typeIn("What the model reads", "Portraits.", "ui-text-area");
    shell.event(dialog(), "submit");
    await shell.settle();
    expect(dialog().props.error).toBe("This workflow was saved for the ComfyUI editor, not in API format.");
    refuse = false;
    shell.event(dialog(), "submit");
    await shell.settle();
    expect(calls("workflows.add").at(-1)?.args).toEqual({ text: "{\"nodes\":[],\"links\":[]}", id: "flux-portrait", name: "Flux Portrait", description: "Portraits." });
    expect(shell.all("ui-form-dialog")).toHaveLength(0);
    expect(shell.all("ui-card")).toHaveLength(3);
  });

  it("edits the name and the defaults, replaces the file, and adds and removes an input", async () => {
    await start({
      "workflows.list": () => list(),
      "workflows.update": () => list(),
      "workflows.replace": () => ({ ...list(), dropped: ["guidance"] }),
      "workflows.literals": () => ({ literals: [{ node: "3", field: "cfg", kind: "number", label: "3 KSampler › cfg" }] }),
      "workflows.addInput": () => list(),
      "workflows.removeInput": () => list(),
    });
    await pressKey(toolbarOf("SDXL"), "edit");
    typeIn("Default: width", "832");
    shell.event(dialog(), "submit");
    await shell.settle();
    expect(calls("workflows.update")[0]?.args).toEqual({ id: "sdxl", name: "SDXL", description: "", defaults: { width: 832, seed: null } });
    await pressKey(toolbarOf("SDXL"), "replace");
    typeIn("The workflow in API format", "{}", "ui-text-area");
    shell.event(dialog(), "submit");
    await shell.settle();
    expect(calls("workflows.replace")[0]?.args).toEqual({ id: "sdxl", text: "{}", source: "sdxl.json" });
    expect(shell.sent("toast").map((t) => t.text)).toContain("No longer in the file, so removed: guidance.");
    await pressKey(toolbarOf("SDXL"), "input");
    shell.event(shell.one("ui-select"), "change", { value: "3\u0000cfg" });
    await shell.settle();
    expect(shell.one("ui-text-field", { label: "Input name" }).props.value).toBe("cfg");
    shell.event(dialog(), "submit");
    await shell.settle();
    expect(calls("workflows.addInput")[0]?.args).toEqual({ id: "sdxl", name: "cfg", node: "3", field: "cfg" });
    shell.event(shell.one("ui-icon-button", { label: "Remove input width" }), "press");
    await shell.settle();
    expect(calls("workflows.removeInput")[0]?.args).toEqual({ id: "sdxl", name: "width" });
  });

  it("removes a workflow after asking", async () => {
    await start({ "workflows.list": () => list(), "workflows.remove": () => list([workflow()]) });
    await pressKey(toolbarOf("SDXL"), "remove");
    expect(shell.one("ui-confirm").props).toMatchObject({ title: "Remove SDXL?", tone: "danger" });
    shell.event(shell.one("ui-confirm"), "confirm");
    await shell.settle();
    expect(calls("workflows.remove")[0]?.args).toEqual({ id: "sdxl" });
    expect(shell.all("ui-card")).toHaveLength(1);
  });

  it("tests a workflow and reads its outcome when its image ends", async () => {
    let tested = false;
    await start({
      "workflows.list": () => list([workflow({ lastTest: tested ? { at: 9, ok: true, seconds: 3.2 } : null })]),
      "workflows.test": () => job({ id: "rtest123", test: true, final: false, images: [] }),
    });
    await pressKey(toolbarOf("Z-Image Turbo · text to image"), "test");
    expect((toolbarOf("Z-Image Turbo · text to image").props.items as { label: string }[])[0]?.label).toBe("Testing…");
    tested = true;
    shell.viewEvent("jobs", { jobs: [job({ id: "rtest123", test: true, final: true })] });
    await shell.settle();
    expect(shell.text()).toContain("Worked in 3.2 s");
    expect((toolbarOf("Z-Image Turbo · text to image").props.items as { label: string }[])[0]?.label).toBe("Test");
  });

  it("puts a switch back as the backend holds it when the change is refused", async () => {
    await start({ "workflows.list": () => list([workflow()]), "workflows.update": () => { throw new Error("the disk is full"); } });
    const before = shell.one("ui-switch").id;
    shell.event(shell.one("ui-switch"), "change", { checked: false });
    await shell.settle();
    expect(shell.sent("toast").filter((t) => t.tone === "danger").map((t) => t.text)).toEqual(["Could not change the workflow: the disk is full."]);
    expect(calls("workflows.list")).toHaveLength(2);
    expect(shell.one("ui-switch").id).not.toBe(before);
    expect(shell.one("ui-switch").props.checked).toBe(true);
  });

  it("keeps a switch change over a list read before it and answered after", async () => {
    let enabled = true;
    let hold = false;
    let release = () => {};
    await start({
      "workflows.list": () => {
        const read = list([workflow({ enabled })]);
        if (!hold) return read;
        hold = false;
        return new Promise((resolve) => { release = () => resolve(read); });
      },
      "workflows.update": (a) => { enabled = a.enabled === true; return list([workflow({ enabled })]); },
      "workflows.test": () => job({ id: "rtest123", test: true, final: true, images: [] }),
    });
    shell.holdable();
    // A Test that ended reads the list again; its answer is held back.
    hold = true;
    await pressKey(toolbarOf("Z-Image Turbo · text to image"), "test");
    expect(calls("workflows.list")).toHaveLength(2);
    shell.event(shell.one("ui-switch"), "change", { checked: false });
    await shell.settle();
    expect(shell.one("ui-switch").props.checked).toBe(false);
    // The list read before the change comes back after it: the change stays.
    release();
    await shell.settle();
    expect(shell.one("ui-switch").props.checked).toBe(false);
  });

  it("says in the dialog a default that is not of its kind, and keeps an empty seed random", async () => {
    await start({ "workflows.list": () => list(), "workflows.update": () => list() });
    await pressKey(toolbarOf("SDXL"), "edit");
    typeIn("Default: seed", "42x");
    shell.event(dialog(), "submit");
    await shell.settle();
    expect(dialog().props.error).toBe("The seed must be a whole number, not “42x”. Leave it empty for a random seed.");
    typeIn("Default: seed", "1.5");
    typeIn("Default: width", "832.5");
    shell.event(dialog(), "submit");
    await shell.settle();
    expect(dialog().props.error).toBe("The default of width must be a whole number, not “832.5”.");
    expect(calls("workflows.update")).toHaveLength(0);
    typeIn("Default: width", "832");
    typeIn("Default: seed", " ");
    shell.event(dialog(), "submit");
    await shell.settle();
    expect(calls("workflows.update")[0]?.args).toMatchObject({ defaults: { width: 832, seed: null } });
  });

  it("shows a Test's outcome when it ends, though this screen did not start it", async () => {
    let tested = false;
    await start({ "workflows.list": () => list([workflow({ lastTest: tested ? { at: 9, ok: true, seconds: 3.2 } : null })]) });
    // Started before the screen was opened again, or from another window.
    tested = true;
    shell.viewEvent("jobs", { jobs: [job({ id: "rtest999", test: true, final: true })] });
    await shell.settle();
    expect(shell.text()).toContain("Worked in 3.2 s");
    // A run of an agent that ends is no Test: the list is not read again for it.
    shell.viewEvent("jobs", { jobs: [job({ id: "rgen0001", final: true })] });
    await shell.settle();
    expect(calls("workflows.list")).toHaveLength(2);
  });

  it("tells in the dialog why a workflow could not be removed", async () => {
    await start({ "workflows.list": () => list(), "workflows.remove": () => { throw new Error("the disk is full"); } });
    await pressKey(toolbarOf("SDXL"), "remove");
    shell.event(shell.one("ui-confirm"), "confirm");
    await shell.settle();
    expect(shell.one("ui-confirm").props.busy).toBe(false);
    expect(shell.textOf(shell.one("ui-confirm"))).toContain("the disk is full");
  });

  it("ends a test whose image ended before the backend answered it", async () => {
    let told = false;
    await start({
      "workflows.list": () => list([workflow({ lastTest: told ? { at: 9, ok: true, seconds: 3.2 } : null })]),
      "workflows.test": () => {
        told = true;
        shell.viewEvent("jobs", { jobs: [job({ id: "rtest123", test: true, final: true })] });
        return job({ id: "rtest123", test: true, final: false, images: [] });
      },
    });
    await pressKey(toolbarOf("Z-Image Turbo · text to image"), "test");
    expect((toolbarOf("Z-Image Turbo · text to image").props.items as { label: string }[])[0]?.label).toBe("Test");
    expect(shell.text()).toContain("Worked in 3.2 s");
  });

  it("tells a list it cannot read in a toast", async () => {
    await start({ "workflows.list": () => { throw new Error("busy"); } });
    expect(shell.sent("toast").filter((t) => t.tone === "danger").map((t) => t.text)).toEqual(["Could not ask the plugin's backend: busy."]);
    expect(shell.text()).toContain("Workflows not loaded");
  });
});

// The ComfyUI tab against a stand-in shell and backend: the bar over ComfyUI's frame, the place
// that starts it, the folder dialog, and the image page.

import { describe, expect, it, vi } from "vitest";
import { FakeShell, retire, type Handler } from "./fakeShell.ts";
import { DOWN, UP, image, job, list } from "./fixtures.ts";
import "./loadViews.ts";

let shell: FakeShell;
let last: FakeShell | undefined;

async function start(handlers: Record<string, Handler>, path: string[] = []) {
  await retire(last);
  shell = last = new FakeShell(handlers);
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init("shell.tab", { tab: "comfyui", path, query: {} });
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

const toasts = (tone?: string) => shell.sent("toast").filter((m) => tone === undefined || m.tone === tone).map((m) => String(m.text));
const calls = (name: string) => shell.calls.filter((c) => c.handler === name);
const press = async (tag: string, text: string, name = "press", payload: unknown = null) => {
  shell.event(shell.byText(tag, text), name, payload);
  await shell.settle();
};
const toolbar = async (key: string) => {
  shell.event(shell.find("ui-page-toolbar"), "press", { key });
  await shell.settle();
};

describe("the ComfyUI tab while ComfyUI runs", () => {
  it("frames ComfyUI under a slim bar, with no height so the shell gives it the room left", async () => {
    await start({ "state.read": () => UP });
    expect(shell.one("ui-frame").props).toEqual({ src: "http://127.0.0.1:8188/", title: "ComfyUI's own interface" });
    expect(shell.one("ui-status").props).toMatchObject({ state: "running", detail: "v0.50.0" });
    const t = shell.text();
    expect(t).toContain("127.0.0.1:8188");
    expect(t).toContain("Idle");
    expect(t).toContain("VRAM 4 GB / 16 GB");
    expect(shell.one("ui-page-header").props).toMatchObject({ title: "ComfyUI", icon: "image" });
    const keys = (shell.find("ui-page-toolbar").props.items as { key: string; show?: string }[]).map((i) => `${i.key}:${i.show ?? "always"}`);
    expect(keys).toEqual(["workflows:auto", "reload:always", "folder:menu"]);
  });

  it("names the run going, stops it alone, and keeps the frame while the bar changes", async () => {
    let state: unknown = { ...UP, current: job({ final: false, images: [image({ state: "running", startedAt: 1 })] }), queue: { running: 1, pending: 2 } };
    await start({ "state.read": () => state, "job.cancel": () => ({ stopped: 1, job: job() }) });
    expect(shell.text()).toContain("Making “a red fox in the snow” for Logo ideas");
    expect(shell.text()).toContain("3 in the queue");
    const frame = shell.one("ui-frame").id;
    await press("ui-button", "Stop run");
    expect(calls("job.cancel")[0]?.args).toEqual({ job: "rabc1234" });
    expect(toasts()).toContain("Stopped the image.");
    state = UP;
    await shell.settle();
    expect(shell.one("ui-frame").id).toBe(frame);
  });

  it("reloads the frame, opens the workflows, and offers Stop ComfyUI only for its own run", async () => {
    await start({ "state.read": () => ({ ...UP, run: { id: "x1", state: "running", live: true, lastLines: [] } }), "comfy.stop": () => ({ stopped: true }), "workflows.list": () => ({ workflows: [], max: 20, comfyUp: true }) });
    await toolbar("reload");
    expect(shell.one("ui-frame").props.src).toBe("http://127.0.0.1:8188/?papote=1");
    await toolbar("stop");
    expect(calls("comfy.stop")).toHaveLength(1);
    await toolbar("workflows");
    expect(shell.sent("navigate").at(-1)).toMatchObject({ path: ["workflows"] });
  });

  it("names a run Papote did not queue as busy, with nothing to stop it", async () => {
    await start({ "state.read": () => ({ ...UP, queue: { running: 1, pending: 0 } }) });
    expect(shell.text()).toContain("Busy with a run not started from Papote");
    expect(shell.text()).toContain("1 in the queue");
    expect(shell.text()).not.toContain("Idle");
    expect(shell.all("ui-button").map((b) => shell.textOf(b))).not.toContain("Stop run");
    const keys = (shell.find("ui-page-toolbar").props.items as { key: string }[]).map((i) => i.key);
    expect(keys).not.toContain("stop");
  });
});

describe("the ComfyUI tab while ComfyUI does not run", () => {
  it("says so as a state, with the folder found and Start, and no red text", async () => {
    await start({ "state.read": () => DOWN });
    expect(shell.all("ui-frame")).toHaveLength(0);
    expect(shell.one("ui-empty").props).toMatchObject({ title: "ComfyUI is not running" });
    expect(shell.text()).toContain("C:\\Comfy (found)");
    expect(shell.one("ui-checkbox").props).toMatchObject({ label: "Start it when an agent asks for an image", checked: true, detail: "Agents can start it once you have started it here." });
    expect(shell.all("ui-text").some((n) => n.props.tone === "danger")).toBe(false);
  });

  it("with no folder known, says why Start is greyed and offers to choose it", async () => {
    let state: unknown = { ...DOWN, folder: null, found: null, command: null };
    await start({ "state.read": () => state, "config.set": () => { state = { ...DOWN, folder: "D:\\ComfyUI" }; return {}; } });
    expect(shell.one("ui-empty").props.text).toBe("Papote does not know where ComfyUI is on this computer yet. Choose its folder to start it here.");
    expect(shell.byText("ui-button", "Start ComfyUI").props.disabled).toBe(true);
    await press("ui-button", "Choose folder");
    shell.event(shell.one("ui-text-field"), "input", { value: "D:\\ComfyUI" });
    shell.event(shell.one("ui-form-dialog"), "submit");
    await shell.settle();
    expect(shell.byText("ui-button", "Start ComfyUI").props.disabled).toBe(false);
    expect(shell.one("ui-empty").props.text).toContain("Start it here");
    expect(shell.all("ui-button").map((b) => shell.textOf(b))).not.toContain("Choose folder");
  });

  it("starts it from the folder, and tells a failed start in a toast", async () => {
    let fail = true;
    await start({ "state.read": () => DOWN, "comfy.start": () => { if (fail) throw new Error("No ComfyUI to start in C:\\Comfy"); return { started: true }; } });
    await press("ui-button", "Start ComfyUI");
    expect(calls("comfy.start")[0]?.args).toEqual({ folder: "C:\\Comfy" });
    expect(toasts("danger")).toEqual(["Could not start ComfyUI: No ComfyUI to start in C:\\Comfy."]);
    fail = false;
    await press("ui-button", "Start ComfyUI");
    expect(calls("comfy.start")).toHaveLength(2);
  });

  it("while starting, says so with Stop, and tells once a run that failed", async () => {
    let state: unknown = { ...DOWN, run: { id: "x1", state: "running", live: true, lastLines: [] } };
    await start({ "state.read": () => state, "comfy.stop": () => ({}) });
    expect(shell.one("ui-empty").props.title).toBe("ComfyUI is starting");
    state = { ...DOWN, run: { id: "x1", state: "failed", live: false, exitCode: 1, lastLines: ["Starting", "Traceback: CUDA error"] } };
    await press("ui-button", "Stop ComfyUI");
    expect(toasts("danger")).toEqual(["ComfyUI stopped: Traceback: CUDA error."]);
  });

  it("keeps whether agents may start it", async () => {
    await start({ "state.read": () => DOWN, "config.set": () => ({}) });
    shell.event(shell.one("ui-checkbox"), "change", { checked: false });
    await shell.settle();
    expect(calls("config.set")[0]?.args).toEqual({ startForAgents: false });
  });

  it("changes the folder in a dialog: a whole path, the backend's refusal in the dialog", async () => {
    let refuse = true;
    await start({ "state.read": () => DOWN, "config.set": () => { if (refuse) throw new Error("A drive's root is not ComfyUI's folder"); return {}; } });
    await press("ui-button", "Change folder");
    const field = shell.one("ui-text-field");
    expect(field.props.value).toBe("C:\\Comfy");
    shell.event(field, "input", { value: "relative" });
    shell.event(shell.one("ui-form-dialog"), "submit");
    await shell.settle();
    expect(shell.one("ui-form-dialog").props.error).toBe("Give the folder's whole path.");
    shell.event(shell.one("ui-text-field"), "input", { value: "D:\\" });
    shell.event(shell.one("ui-form-dialog"), "submit");
    await shell.settle();
    expect(shell.one("ui-form-dialog").props.error).toBe("A drive's root is not ComfyUI's folder");
    refuse = false;
    shell.event(shell.one("ui-text-field"), "input", { value: "D:\\ComfyUI" });
    shell.event(shell.one("ui-form-dialog"), "submit");
    await shell.settle();
    expect(calls("config.set").at(-1)?.args).toEqual({ folder: "D:\\ComfyUI" });
    expect(shell.all("ui-form-dialog")).toHaveLength(0);
    await press("ui-button", "Change folder");
    shell.event(shell.one("ui-form-dialog"), "close", {});
    await shell.settle();
    expect(shell.all("ui-form-dialog")).toHaveLength(0);
  });

  it("tells a backend it cannot ask in a toast with Retry", async () => {
    await start({ "state.read": () => { throw new Error("the plugin stopped"); } });
    expect(toasts("danger")).toEqual(["Could not ask the plugin's backend: the plugin stopped."]);
    expect(shell.one("ui-spinner").props.label).toBe("Reading ComfyUI…");
  });
});

describe("the ComfyUI tab's other pages", () => {
  it("shows one image of a run, opened from a card", async () => {
    await start({ "state.read": () => UP, "job.get": () => job() }, ["image", "rabc1234", "1"]);
    expect(shell.one("ui-image").props).toMatchObject({ source: "image.source", args: { id: "rabc1234-1" }, zoom: true });
    expect(shell.all("ui-frame")).toHaveLength(0);
    expect(shell.all("ui-button").map((b) => shell.textOf(b))).not.toContain("Open");
    shell.event(shell.find("ui-page-toolbar"), "press", { key: "back" });
    await shell.settle();
    expect(shell.sent("navigate").at(-1)).toMatchObject({ path: [] });
  });

  it("says an address it does not know", async () => {
    await start({ "state.read": () => UP }, ["nothing"]);
    expect(shell.one("ui-empty").props.title).toBe("No such image");
    await press("ui-button", "Back to ComfyUI");
    expect(shell.sent("navigate").at(-1)).toMatchObject({ path: [] });
  });

  it("follows the address to the workflows and back", async () => {
    await start({ "state.read": () => UP, "workflows.list": () => ({ workflows: [], max: 20, comfyUp: true }) });
    shell.context({ tab: "comfyui", path: ["workflows"], query: {} });
    await shell.settle();
    expect(shell.find("ui-page-header").props.title).toBe("Agent workflows");
    shell.context({ tab: "comfyui", path: [], query: {} });
    await shell.settle();
    expect(shell.all("ui-frame")).toHaveLength(1);
  });

  it("builds the workflows afresh at each visit and in another locale, each read again", async () => {
    await start({ "state.read": () => UP, "workflows.list": () => list() });
    for (const path of [["workflows"], [], ["workflows"]]) {
      shell.context({ tab: "comfyui", path, query: {} });
      await shell.settle();
    }
    expect(shell.refused).toEqual([]);
    expect(shell.find("ui-page-header").props.title).toBe("Agent workflows");
    expect(shell.all("ui-card")).toHaveLength(2);
    expect(calls("workflows.list")).toHaveLength(2);
    shell.init("shell.tab", { tab: "comfyui", path: ["workflows"], query: {} }, "regular", "fr-FR");
    await shell.settle();
    expect(shell.refused).toEqual([]);
    expect(calls("workflows.list")).toHaveLength(3);
    expect(shell.all("ui-card")).toHaveLength(2);
    expect(shell.all("ui-spinner")).toHaveLength(0);
  });

  it("stops following an image once its page is left", async () => {
    await start({ "state.read": () => UP, "job.get": () => job({ final: false }), "workflows.list": () => list() }, ["image", "rabc1234", "1"]);
    expect(shell.all("ui-image")).toHaveLength(1);
    shell.context({ tab: "comfyui", path: ["workflows"], query: {} });
    await shell.settle();
    const reads = calls("job.get").length;
    shell.viewEvent("jobs", { jobs: [job({ images: [image(), image({ id: "rabc1234-2" })] })] });
    shell.post({ t: "hidden" });
    shell.post({ t: "visible" });
    await shell.settle();
    expect(shell.find("ui-page-header").props.title).toBe("Agent workflows");
    expect(shell.all("ui-image")).toHaveLength(0);
    expect(calls("job.get")).toHaveLength(reads);
  });

  it("reads the workflows again when ComfyUI starts while they are shown", async () => {
    let state: unknown = DOWN;
    await start({ "state.read": () => state, "workflows.list": () => list(undefined, { comfyUp: state === UP }) }, ["workflows"]);
    const testItem = () => (shell.find("ui-toolbar", (n) => n.props.label === "SDXL").props.items as { key: string; disabled?: boolean }[])[0];
    expect(testItem()?.disabled).toBe(true);
    state = UP;
    // Shown again, the tab reads the state at once rather than at its next turn.
    shell.post({ t: "hidden" });
    shell.post({ t: "visible" });
    await shell.settle();
    expect(calls("workflows.list")).toHaveLength(2);
    expect(testItem()?.disabled).toBe(false);
  });

  it("draws again in another locale", async () => {
    await start({ "state.read": () => UP });
    shell.init("shell.tab", { tab: "comfyui", path: [], query: {} }, "regular", "fr-FR");
    await shell.settle();
    expect(shell.refused).toEqual([]);
    expect(shell.all("ui-frame")).toHaveLength(1);
  });
});

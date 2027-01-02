// The image card against a stand-in shell and backend: the image and its facts, the run while it
// is made, Cancel, Make a variation, the buttons, and a card the backend no longer knows.

import { describe, expect, it, vi } from "vitest";
import { FakeShell, retire, type Handler } from "./fakeShell.ts";
import { image, job } from "./fixtures.ts";
import "./loadViews.ts";

let shell: FakeShell;
let last: FakeShell | undefined;

const DATA = { v: 1, job: "rabc1234", prompt: "a red fox in the snow", workflow: "z-image-turbo", workflowName: "Z-Image Turbo", width: 1024, height: 1024, steps: 8, seeds: [42],
  received: "Made 1 image in 2.5 s with Z-Image Turbo (z-image-turbo).\nImage rabc1234-1: saved to C:\\out\\a.png" };

async function start(handlers: Record<string, Handler>, data: unknown = DATA) {
  await retire(last);
  shell = last = new FakeShell(handlers);
  shell.install();
  vi.resetModules();
  await import("../views/card.ts");
  shell.init("conversation.card", { id: "card1", kind: "image", data });
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

const calls = (name: string) => shell.calls.filter((c) => c.handler === name);
const press = async (text: string) => {
  shell.event(shell.byText("ui-button", text), "press");
  await shell.settle();
};

describe("the image card", () => {
  it("shows the image, its facts, its buttons and what the model received folded to its first line", async () => {
    await start({ "job.get": () => job() });
    expect(shell.one("ui-image").props).toMatchObject({ source: "image.source", args: { id: "rabc1234-1" }, label: "Image made by ComfyUI from “a red fox in the snow”" });
    const facts = Object.fromEntries(shell.all("ui-kv-item").map((n) => [n.props.label, shell.textOf(n)]));
    expect(facts).toEqual({ Prompt: "a red fox in the snow", Workflow: "Z-Image Turbo", Size: "1024 × 1024", Seed: "42", Time: "2.5 s", File: "C:\\Comfy\\ComfyUI\\output\\papote_00001_.png" });
    expect(shell.all("ui-button").map((b) => shell.textOf(b))).toEqual(["Open", "Copy path", "Show in folder", "Make a variation"]);
    expect(shell.one("ui-disclosure").props).toEqual({ label: "What the model received", detail: "Made 1 image in 2.5 s with Z-Image Turbo (z-image-turbo).", keep: "received:rabc1234" });
  });

  it("keeps its zoom and its fold through `keep` alone: nothing of the conversation reaches the workspace's store", async () => {
    await start({ "job.get": () => job() });
    expect(shell.one("ui-image").props.keep).toBe("zoom:rabc1234-1");
    shell.event(shell.one("ui-disclosure"), "toggle", { open: true });
    await shell.settle();
    expect(shell.sent("state-get")).toEqual([]);
    expect(shell.sent("state-set")).toEqual([]);
    expect(shell.kept.size).toBe(0);
  });

  it("opens the image in the tab, copies its path and shows its folder", async () => {
    await start({ "job.get": () => job(), "papote:reveal": () => ({ opened: "C:\\Comfy\\ComfyUI\\output" }) });
    await press("Open");
    expect(shell.sent("navigate").at(-1)).toMatchObject({ route: "papote:comfyui/image/rabc1234/1" });
    await press("Copy path");
    expect(shell.sent("copy-text").at(-1)).toMatchObject({ text: "C:\\Comfy\\ComfyUI\\output\\papote_00001_.png" });
    expect(shell.sent("toast").map((t) => t.text)).toContain("Path copied.");
    await press("Show in folder");
    expect(calls("papote:reveal")[0]?.args).toEqual({ path: "C:\\Comfy\\ComfyUI\\output\\papote_00001_.png" });
  });

  it("while the image is made: where it is, the time, and Cancel for this run only", async () => {
    const current = job({ final: false, images: [image({ state: "running", startedAt: 1, seconds: null, file: null, path: null })] });
    await start({ "job.get": () => current, "job.cancel": (args) => ({ stopped: 1, job: job({ id: args.job, images: [image({ state: "cancelled", file: null, path: null })] }) }) });
    expect(shell.text()).toContain("Generating");
    expect(shell.one("ui-time").props).toMatchObject({ at: 1, mode: "duration" });
    expect(shell.one("ui-progress").props.value).toBeNull();
    expect(shell.text()).toContain("8 steps · ComfyUI tells its steps only to its own page");
    await press("Cancel");
    expect(calls("job.cancel")[0]?.args).toEqual({ job: "rabc1234" });
    expect(shell.text()).toContain("Cancelled");
    expect(shell.sent("toast").map((t) => t.text)).toEqual(["Stopped the image."]);
  });

  it("says so when ComfyUI could not confirm the cancel", async () => {
    const current = job({ final: false, images: [image({ state: "queued", file: null, path: null })] });
    await start({ "job.get": () => current, "job.cancel": () => ({ stopped: 0, unsure: 1, job: current }) });
    await press("Cancel");
    expect(shell.sent("toast").map((t) => t.text)).toEqual(["ComfyUI could not confirm the image is stopped: it is not sent again, and shows here if it is made."]);
  });

  it("follows the run from the backend's event", async () => {
    await start({ "job.get": () => job({ final: false, images: [image({ state: "queued", ahead: 1, file: null, path: null })] }) });
    expect(shell.text()).toContain("Waiting in ComfyUI's queue, 1 ahead");
    shell.viewEvent("jobs", { jobs: [job({ id: "rother12" }), job()] });
    await shell.settle();
    expect(shell.all("ui-image")).toHaveLength(1);
  });

  it("makes a variation and shows it, with the images to step through", async () => {
    const two = job({ final: false, images: [image(), image({ id: "rabc1234-2", state: "queued", seed: 7, file: null, path: null })] });
    let current = job();
    await start({ "job.get": () => current, "job.variation": () => (current = two) });
    await press("Make a variation");
    expect(shell.text()).toContain("2 of 2");
    expect(shell.text()).toContain("Waiting in ComfyUI's queue");
    shell.event(shell.one("ui-icon-button", { label: "Previous image" }), "press");
    await shell.settle();
    expect(shell.text()).toContain("1 of 2");
    expect(shell.all("ui-image")).toHaveLength(1);
  });

  it("keeps the image shown while a read changes nothing, and draws one that does", async () => {
    let current = job({ final: false, now: 1, images: [image(), image({ id: "rabc1234-2", state: "running", startedAt: 1, seconds: null, file: null, path: null })] });
    await start({ "job.get": () => current });
    const shown = shell.one("ui-image").id;
    current = { ...current, now: 2 };
    shell.post({ t: "hidden" });
    shell.post({ t: "visible" });
    await shell.settle();
    expect(calls("job.get")).toHaveLength(2);
    expect(shell.one("ui-image").id).toBe(shown);
    current = job({ images: [image(), image({ id: "rabc1234-2" })] });
    shell.post({ t: "hidden" });
    shell.post({ t: "visible" });
    await shell.settle();
    expect(shell.text()).toContain("1 of 2");
    expect(shell.all("ui-button").map((b) => shell.textOf(b))).toContain("Make a variation");
  });

  it("keeps a variation an event told over a reply read before it", async () => {
    let first = true;
    const two = job({ final: false, images: [image(), image({ id: "rabc1234-2", state: "queued", file: null, path: null })] });
    await start({
      "job.get": () => {
        if (!first) return two;
        first = false;
        shell.viewEvent("jobs", { jobs: [two] });
        return job();
      },
    });
    // The run as the event told it, its two images: the reply with one was older.
    expect(shell.text()).toContain("1 of 2");
    shell.event(shell.one("ui-icon-button", { label: "Next image" }), "press");
    await shell.settle();
    expect(shell.text()).toContain("Waiting in ComfyUI's queue");
  });

  it("says a run no longer kept, and a card of another version", async () => {
    await start({ "job.get": () => { throw new Error("This run is no longer kept: the plugin keeps the last 100."); } });
    expect(shell.text()).toBe("This image is no longer kept: the plugin keeps the last 100 runs.");
    await start({}, { something: 1 });
    expect(shell.text()).toBe("This card was made by another version of the ComfyUI plugin.");
  });

  it("tells a failed image, and a failed cancel in a toast", async () => {
    await start({ "job.get": () => job({ images: [image({ state: "failed", error: "KSampler failed: out of memory", file: null, path: null })] }) });
    expect(shell.text()).toContain("No image: KSampler failed: out of memory");
    expect(shell.all("ui-button")).toHaveLength(0);
    await start({ "job.get": () => job({ final: false, images: [image({ state: "waiting", file: null, path: null })] }), "job.cancel": () => { throw new Error("ComfyUI did not answer"); } });
    await press("Cancel");
    expect(shell.sent("toast").filter((t) => t.tone === "danger").map((t) => t.text)).toEqual(["Could not stop the run: ComfyUI did not answer."]);
  });
});

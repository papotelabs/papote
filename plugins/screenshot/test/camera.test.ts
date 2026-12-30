// The camera view (views/camera.ts) against a stand-in shell (fakeShell.ts): when it sets
// `ui-capture`'s `open`, and what it does on `done`, `cancel` and `error`. Each test also checks
// that the shell refused no record and that the view reported no `error`.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { FakeShell } from "./fakeShell.ts";
import "./loadCamera.ts";

let shell: FakeShell;

beforeEach(async () => {
  shell = new FakeShell();
  shell.install();
  vi.resetModules();
  await import("../views/camera.ts");
  shell.init();
  await shell.settle();
});

afterEach(() => {
  expect(shell.refused).toEqual([]);
  expect(shell.messages.filter((m) => m.t === "error")).toEqual([]);
});

const camera = () => shell.find("ui-icon-button");
const capture = () => shell.find("ui-capture");

async function press(): Promise<void> {
  shell.event(camera(), "press", null);
  await shell.settle();
}

/** The records of the last `mutations` message the view sent. */
function lastBatch(): unknown[] | undefined {
  return shell.messages.filter((m) => m.t === "mutations").at(-1)?.records;
}

async function says(name: string, payload: unknown): Promise<void> {
  shell.event(capture(), name, payload);
  await shell.settle();
}

describe("the camera view", () => {
  it("draws the camera, labelled, and a closed capture", () => {
    expect(camera().props).toMatchObject({ icon: "camera", label: "Screenshot" });
    expect(camera().events).toContain("press");
    expect(capture().props).toEqual({ open: false });
    expect(capture().events).toEqual(expect.arrayContaining(["done", "cancel", "error"]));
  });

  it("opens a capture on a press, in the same turn", async () => {
    shell.event(camera(), "press", null);
    await shell.settle();
    expect(capture().props.open).toBe(true);
    expect(shell.opens(capture())).toEqual([true]);
  });

  it("opens a capture on the command's notice", async () => {
    shell.viewEvent("capture", { source: "key" });
    await shell.settle();
    expect(capture().props.open).toBe(true);
  });

  it("passes a global key's handle with `open`, in one batch", async () => {
    shell.viewEvent("capture", { source: "global", capture: "cap-1" });
    await shell.settle();
    expect(capture().props).toMatchObject({ handle: "cap-1", open: true });
    expect(lastBatch()).toEqual([
      { op: "prop", id: capture().id, name: "handle", value: "cap-1" },
      { op: "prop", id: capture().id, name: "open", value: true },
    ]);
  });

  it.each([
    ["no handle", { source: "key" }],
    ["a handle that is not a string", { source: "global", capture: 7 }],
    ["no data", null],
  ])("clears the handle with `open` on a notice with %s", async (_what, data) => {
    shell.viewEvent("capture", data);
    await shell.settle();
    expect(lastBatch()).toEqual([
      { op: "prop", id: capture().id, name: "handle", value: null },
      { op: "prop", id: capture().id, name: "open", value: true },
    ]);
  });

  it("clears the handle on a press", async () => {
    await press();
    expect(capture().props).toMatchObject({ handle: null, open: true });
  });

  it("asks again on every press, so a lost `done` does not leave the camera dead", async () => {
    await press();
    await press();
    shell.viewEvent("capture", { source: "palette" });
    await shell.settle();
    expect(shell.opens(capture())).toEqual([true, true, true]);
  });

  it.each([
    ["done", { copied: true }],
    ["cancel", { reason: "escape" }],
    ["cancel", { reason: "button" }],
  ])("closes on %s, and opens again on the next press", async (name, payload) => {
    await press();
    await says(name, payload);
    expect(capture().props.open).toBe(false);
    await press();
    expect(shell.opens(capture())).toEqual([true, false, true]);
    expect(shell.toasts()).toEqual([]);
  });

  it("keeps the capture open on clipboard-failed, without a toast", async () => {
    await press();
    await says("error", { code: "clipboard-failed", message: "The clipboard refused the image." });
    expect(capture().props.open).toBe(true);
    expect(shell.toasts()).toEqual([]);
    await press();
    expect(shell.opens(capture())).toEqual([true, true]);
  });

  it.each(["no-permission", "no-gesture", "capture-failed"])("closes on %s and shows its message", async (code) => {
    await press();
    await says("error", { code, message: `It failed: ${code}.` });
    expect(capture().props.open).toBe(false);
    expect(shell.toasts()).toEqual([expect.objectContaining({ text: `It failed: ${code}.`, tone: "danger" })]);
    await press();
    expect(shell.opens(capture())).toEqual([true, false, true]);
  });

  it("says the capture failed when an error comes without a message", async () => {
    await press();
    await says("error", { code: "capture-failed" });
    expect(shell.toasts().map((t) => t.text)).toEqual(["The screenshot failed."]);
  });

  it("sends the camera's label again when the locale changes", async () => {
    const before = shell.records.length;
    shell.init("fr-FR");
    await shell.settle();
    expect(shell.records.slice(before)).toEqual([{ op: "prop", id: camera().id, name: "label", value: "Screenshot" }]);
  });
});

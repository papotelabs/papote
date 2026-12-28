// @vitest-environment jsdom
// Whether a view's `ui-capture` may open: the plugin's grant (`PluginView.host`) and the person's
// input just before. And the copy to the clipboard, with a browser that refuses it.

import { afterEach, describe, expect, it } from "vitest";
import { copyImage, type ClipboardHost } from "../src/capture/clipboard";
import { GESTURE_MS, captureRefusal, lastInput, noteCommandInput, noteInput, resetInputs, watchInputs } from "../src/capture/grant";

const BOTH = ["capture.window", "clipboard.write"];

describe("the grant check", () => {
  it("opens with both capabilities and an input just before", () => {
    expect(captureRefusal(BOTH, 1000, 1000 + GESTURE_MS)).toBeNull();
    expect(captureRefusal([...BOTH, "capture.screen", "globalKey"], 5000, 5001)).toBeNull();
  });

  it("refuses a plugin whose grant lacks capture.window or clipboard.write, naming what is missing", () => {
    expect(captureRefusal(["clipboard.write"], 0, 1)).toEqual({ code: "no-permission", missing: "capture.window" });
    expect(captureRefusal(["capture.window"], 0, 1)).toEqual({ code: "no-permission", missing: "clipboard.write" });
    // capture.screen is the desktop's: it does not stand for capture.window.
    expect(captureRefusal(["capture.screen", "clipboard.write"], 0, 1)).toEqual({ code: "no-permission", missing: "capture.window" });
  });

  it("refuses a plugin that is not found, or not added (an empty list)", () => {
    expect(captureRefusal(undefined, 0, 1)?.code).toBe("no-permission");
    expect(captureRefusal([], 0, 1)?.code).toBe("no-permission");
  });

  it("checks the grant before the input: a plugin without it learns nothing of the person's inputs", () => {
    expect(captureRefusal([], null, 1)?.code).toBe("no-permission");
  });

  it("refuses without an input, or with one older than a second", () => {
    expect(captureRefusal(BOTH, null, 10)).toEqual({ code: "no-gesture" });
    expect(captureRefusal(BOTH, 1000, 1001 + GESTURE_MS)).toEqual({ code: "no-gesture" });
    // A clock that went back is not a recent input.
    expect(captureRefusal(BOTH, 2000, 1000)).toEqual({ code: "no-gesture" });
  });
});

describe("watching the person's inputs", () => {
  afterEach(() => { resetInputs(); });

  /** A page that holds its listeners, to send them events aimed at an element. */
  function page() {
    const listeners = new Map<string, (e: Event) => void>();
    const target = { addEventListener: (type: string, fn: (e: Event) => void) => { listeners.set(type, fn); } };
    const send = (type: string, isTrusted: boolean, at: EventTarget | null) => { listeners.get(type)?.({ isTrusted, target: at } as unknown as Event); };
    return { target: target as unknown as Pick<Document, "addEventListener">, send, listeners };
  }

  /** A view's root with a button in it, and a control outside any view. */
  function elements() {
    const view = document.createElement("section");
    view.dataset.view = "board";
    const inside = document.createElement("button");
    view.append(inside);
    const other = document.createElement("section");
    other.dataset.view = "other";
    const outside = document.createElement("button");
    return { view, inside, other, outside };
  }

  it("notes a press and a key made by the person inside a view, in the capture phase", () => {
    const p = page();
    const { view, inside } = elements();
    let now = 100;
    watchInputs(p.target, () => now);
    expect([...p.listeners.keys()]).toEqual(["pointerdown", "keydown"]);
    expect(lastInput(view)).toBeNull();
    p.send("pointerdown", true, inside);
    expect(lastInput(view)).toBe(100);
    now = 250;
    p.send("keydown", true, inside);
    expect(lastInput(view)).toBe(250);
  });

  it("counts only the presses inside the view that asks: not another view's, not the window's", () => {
    const p = page();
    const { view, inside, other, outside } = elements();
    watchInputs(p.target, () => 7);
    p.send("pointerdown", true, outside);
    p.send("keydown", true, null);
    expect(lastInput(view)).toBeNull();
    p.send("pointerdown", true, inside);
    expect(lastInput(view)).toBe(7);
    expect(lastInput(other)).toBeNull();
    expect(lastInput()).toBeNull();
  });

  it("counts the system-wide key for every view, and the later of the two", () => {
    const p = page();
    const { view, inside, other } = elements();
    let now = 10;
    watchInputs(p.target, () => now);
    noteInput(() => 500);
    expect(lastInput(other)).toBe(500);
    expect(lastInput()).toBe(500);
    p.send("pointerdown", true, inside);
    expect(lastInput(view)).toBe(500);
    now = 900;
    p.send("pointerdown", true, inside);
    expect(lastInput(view)).toBe(900);
  });

  it("counts a command the shell ran for the person as an input of its plugin's views only", () => {
    const { view, other } = elements();
    view.dataset.plugin = "screenshot";
    other.dataset.plugin = "git";
    noteCommandInput("screenshot", () => 300);
    expect(lastInput(view)).toBe(300);
    expect(lastInput(other)).toBeNull();
    expect(lastInput()).toBeNull();
    noteInput(() => 400);
    expect(lastInput(view)).toBe(400);
  });

  it("ignores an event a script made: it is not the person's", () => {
    const p = page();
    const { view, inside } = elements();
    watchInputs(p.target, () => 42);
    p.send("keydown", false, inside);
    p.send("pointerdown", false, inside);
    expect(lastInput(view)).toBeNull();
  });
});

describe("the copy to the clipboard", () => {
  const png = new Blob(["png"], { type: "image/png" });
  const item = (items: Record<string, Blob>) => items as unknown as ClipboardItem;

  it("writes one item holding the PNG and nothing else", async () => {
    const written: unknown[] = [];
    const host: ClipboardHost = { clipboard: { write: (items) => { written.push(...items); return Promise.resolve(); } }, makeItem: item };
    await copyImage(png, host);
    expect(written).toEqual([{ "image/png": png }]);
  });

  it("says when the browser cannot put an image on the clipboard", async () => {
    await expect(copyImage(png, { clipboard: undefined, makeItem: item })).rejects.toThrow("This browser cannot put an image on the clipboard.");
    await expect(copyImage(png, { clipboard: { write: () => Promise.resolve() }, makeItem: null })).rejects.toThrow("cannot put an image");
  });

  it("says why a refused write failed", async () => {
    const host: ClipboardHost = { clipboard: { write: () => Promise.reject(new Error("Document is not focused.")) }, makeItem: item };
    await expect(copyImage(png, host)).rejects.toThrow("Could not copy the screenshot to the clipboard: Document is not focused.");
  });
});

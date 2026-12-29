// A view's `open-external` and `copy-text` (wiki: Remote rendering, "Leaving the view: an address,
// the clipboard"): https only, the person's press told to the view within a second, the grant.

import { describe, expect, it, vi } from "vitest";
import { ACT_GESTURE_MS, COPY_TEXT_MAX_BYTES, TOAST_CAUSE_MAX } from "@papote/plugin";
import { parseToast, parseWorkerMessage } from "../src/plugins/protocol";
import { ViewRuntime } from "../src/plugins/runtime";
import { ViewActs, type ViewActDeps } from "../src/plugins/viewActs";
import { createToastList } from "../src/state/toastList";
import { FakeWorker } from "./fakes";

/** A DOM event as the page dispatches it; jsdom cannot make a trusted one. */
const press = (type = "click", isTrusted = true) => ({ type, isTrusted }) as unknown as Event;

function acts(over: Partial<ViewActDeps> = {}) {
  let now = 1000;
  let current: Event | undefined;
  const open = vi.fn<(href: string) => Promise<"browser">>(() => Promise.resolve("browser"));
  const writeText = vi.fn<(text: string) => Promise<void>>(() => Promise.resolve());
  const a = new ViewActs({
    grant: () => ["clipboard.write"],
    open,
    clipboard: () => ({ writeText }),
    currentEvent: () => current,
    now: () => now,
    ...over,
  });
  /** The runtime told the view of a DOM event `e` (null: outside any), at the current time. */
  const told = (e: Event | null = press()) => {
    current = e ?? undefined;
    a.note();
    current = undefined;
  };
  return { a, open, writeText, told, later: (ms: number) => { now += ms; } };
}

describe("openExternal from a view", () => {
  it("opens only a well-formed https: address", async () => {
    const { a, open, told } = acts();
    for (const url of ["http://example.com", "javascript:alert(1)", "file:///C:/x", "https://user:pw@example.com", "not a url", ""]) {
      told();
      await expect(a.openExternal(url)).rejects.toMatchObject({ code: "not-https" });
    }
    expect(open).not.toHaveBeenCalled();
  });

  it("needs the person's press told to the view within the window, and opens one address per press", async () => {
    const { a, open, told, later } = acts();
    await expect(a.openExternal("https://github.com/papotelabs")).rejects.toMatchObject({ code: "no-gesture" });
    told();
    later(ACT_GESTURE_MS - 1);
    await a.openExternal("https://github.com/papotelabs");
    expect(open).toHaveBeenCalledWith("https://github.com/papotelabs");
    await expect(a.openExternal("https://example.com")).rejects.toMatchObject({ code: "no-gesture" });
    told(press("keydown"));
    later(ACT_GESTURE_MS + 1);
    await expect(a.openExternal("https://example.com")).rejects.toMatchObject({ code: "no-gesture" });
    expect(open).toHaveBeenCalledTimes(1);
  });

  it("counts the events that follow a press's start as that press, and a held key's repeat as no new one", () => {
    const { a, told, later } = acts();
    told(press("keydown"));
    expect(a.takeProposal()).toBe(true);
    later(50);
    told(press("click"));
    expect(a.takeProposal()).toBe(false);
    later(400);
    told({ type: "keydown", isTrusted: true, repeat: true } as unknown as Event);
    expect(a.takeProposal()).toBe(false);
    later(ACT_GESTURE_MS);
    told(press("click"));
    expect(a.takeProposal()).toBe(true);
  });

  it("counts the inputs a held key makes in a field as one press, however long it is held", () => {
    const { a, told, later } = acts();
    const input = () => { told(press("input")); };
    told(press("keydown"));
    expect(a.takeAutomation()).toBe(true);
    // Held for three seconds: a repeat and its input every 50 ms, or the inputs alone when the
    // view hears no keydown.
    for (let i = 0; i < 60; i++) {
      later(50);
      if (i % 2 === 0) told({ type: "keydown", isTrusted: true, repeat: true } as unknown as Event);
      input();
      expect(a.takeAutomation()).toBe(false);
      expect(a.takeProposal()).toBe(i === 0);
    }
    // Let go, then a new input after a pause: a new press.
    later(ACT_GESTURE_MS);
    input();
    expect(a.takeAutomation()).toBe(true);
  });

  it("counts two pointer clicks as two presses however close, and a held Enter's clicks on a button as one", () => {
    const { a, told, later } = acts();
    const click = (detail: number) => { told({ type: "click", isTrusted: true, detail } as unknown as Event); };
    // A button whose view hears only clicks: each click is a press.
    click(1);
    expect(a.takeAutomation()).toBe(true);
    later(300);
    click(1);
    expect(a.takeAutomation()).toBe(true);
    // A pointerdown's own click is that press.
    later(300);
    told(press("pointerdown"));
    expect(a.takeAutomation()).toBe(true);
    later(80);
    click(1);
    expect(a.takeAutomation()).toBe(false);
    // Enter held on a button: one keydown, then repeats each making a click of `detail` 0.
    later(ACT_GESTURE_MS);
    told(press("keydown"));
    expect(a.takeAutomation()).toBe(true);
    for (let i = 0; i < 40; i++) {
      later(50);
      told({ type: "keydown", isTrusted: true, repeat: true } as unknown as Event);
      click(0);
      expect(a.takeAutomation()).toBe(false);
    }
  });

  it("does not count an untrusted event, nor one that is not a press (a scroll, a blur, a socket message)", async () => {
    const { a, told } = acts();
    for (const e of [press("click", false), press("scroll"), press("blur"), press("message"), null]) {
      told(e);
      await expect(a.openExternal("https://example.com")).rejects.toMatchObject({ code: "no-gesture" });
    }
  });

  it("says when the system browser could not be reached", async () => {
    const { a, told } = acts({ open: () => Promise.resolve("failed") });
    told();
    await expect(a.openExternal("https://example.com")).rejects.toMatchObject({ code: "open-failed" });
  });
});

describe("copyText from a view", () => {
  it("needs the grant clipboard.write", async () => {
    const { a, writeText, told } = acts({ grant: () => ["capture.window"] });
    told();
    await expect(a.copyText("pid 42")).rejects.toMatchObject({ code: "not-granted" });
    const none = acts({ grant: () => undefined });
    none.told();
    await expect(none.a.copyText("pid 42")).rejects.toMatchObject({ code: "not-granted" });
    expect(writeText).not.toHaveBeenCalled();
  });

  it("needs the person's press within the window", async () => {
    const { a, writeText, told, later } = acts();
    await expect(a.copyText("pid 42")).rejects.toMatchObject({ code: "no-gesture" });
    told(press("pointerup"));
    await a.copyText("pid 42");
    // Copying uses the press up, as opening an address does: a second copy for it is refused.
    await expect(a.copyText("pid 43")).rejects.toMatchObject({ code: "no-gesture" });
    expect(writeText.mock.calls).toEqual([["pid 42"]]);
    // A new press frees one more.
    told(press("keydown"));
    await a.copyText("pid 43");
    expect(writeText.mock.calls).toEqual([["pid 42"], ["pid 43"]]);
    later(ACT_GESTURE_MS + 1);
    await expect(a.copyText("pid 44")).rejects.toMatchObject({ code: "no-gesture" });
  });

  it("refuses a text over the limit as it travels, or one that is not a string", async () => {
    const { a, writeText, told } = acts();
    told();
    await expect(a.copyText("x".repeat(COPY_TEXT_MAX_BYTES))).rejects.toMatchObject({ code: "too-large" });
    // A newline is two bytes as JSON: half as many fit.
    await expect(a.copyText("\n".repeat(COPY_TEXT_MAX_BYTES / 2))).rejects.toMatchObject({ code: "too-large" });
    await expect(a.copyText(null)).rejects.toMatchObject({ code: "too-large" });
    await a.copyText("x".repeat(COPY_TEXT_MAX_BYTES - 2));
    expect(writeText).toHaveBeenCalledTimes(1);
  });

  it("says when the clipboard refused, and a failed write does not use up the press", async () => {
    let fails = true;
    const written: string[] = [];
    const { a, told } = acts({ clipboard: () => ({ writeText: (t: string) => { if (fails) return Promise.reject(new Error("denied")); written.push(t); return Promise.resolve(); } }) });
    told();
    await expect(a.copyText("x")).rejects.toMatchObject({ code: "clipboard-failed" });
    fails = false;
    await a.copyText("y");
    expect(written).toEqual(["y"]);
    await expect(a.copyText("z")).rejects.toMatchObject({ code: "no-gesture" });
    const none = acts({ clipboard: () => undefined });
    none.told();
    await expect(none.a.copyText("x")).rejects.toMatchObject({ code: "clipboard-failed" });
  });
});

describe("a toast action's open", () => {
  it("is read only as a well-formed https: address, and needs no id then", () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => undefined);
    expect(parseToast({ t: "toast", text: "Released", action: { label: "Notes", open: "https://github.com/x/y/releases" } })?.action)
      .toEqual({ label: "Notes", open: "https://github.com/x/y/releases" });
    expect(parseToast({ t: "toast", id: "t", text: "Released", action: { label: "Notes", open: "http://example.com" } })?.action).toBeUndefined();
    expect(warn).toHaveBeenCalledTimes(1);
    expect(parseToast({ t: "toast", text: "Saved", action: { label: "Undo" } })?.action).toBeUndefined();
    warn.mockRestore();
  });

  it("reads a failure's cause as trimmed, cut text, and drops an empty or odd one", () => {
    const cause = (value: unknown) => parseToast({ t: "toast", text: "Could not save", tone: "danger", cause: value })?.cause;
    expect(cause("  exit 128 ")).toBe("exit 128");
    expect(cause("x".repeat(TOAST_CAUSE_MAX + 9))).toHaveLength(TOAST_CAUSE_MAX);
    expect([cause("  "), cause(7), cause(undefined)]).toEqual([undefined, undefined, undefined]);
    // Kept on a failure's toast only: a success tells no error to look into.
    const list = createToastList(3, { set: () => 1, clear: () => undefined, now: () => 0 });
    list.pushView({}, "a", "Demo", { text: "Saved", tone: "success", cause: "x" }, null);
    list.pushView({}, "b", "Demo", { text: "Could not save", tone: "danger", cause: "x" }, null);
    expect(list.list.map((t) => (t.kind === "view" ? t.view.cause : null))).toEqual([undefined, "x"]);
  });

  it("opens the address on the person's press of the shell's button, then tells the view when it has an id", () => {
    const { a, open } = acts();
    const tell = vi.fn();
    a.toastAct({ t: "toast", text: "x", action: { label: "Notes", open: "https://example.com/a" } }, tell)?.();
    expect(open).toHaveBeenCalledWith("https://example.com/a");
    expect(tell).not.toHaveBeenCalled();
    a.toastAct({ t: "toast", id: "t1", text: "x", action: { label: "Notes", open: "https://example.com/b" } }, tell)?.();
    expect(tell).toHaveBeenCalledWith("t1");
    expect(a.toastAct({ t: "toast", text: "x", action: { label: "Undo" } }, tell)).toBeNull();
  });

  it("keeps the address in the list, to show its host", () => {
    const list = createToastList(3, { set: () => 1, clear: () => undefined, now: () => 0 });
    list.pushView({}, "t", "Demo", { text: "Released", action: { label: "Notes", open: "https://github.com/x" } }, () => undefined);
    const shown = list.list[0];
    expect(shown?.kind === "view" ? shown.view : null).toMatchObject({ action: "Notes", href: "https://github.com/x" });
  });
});

describe("the messages and the runtime", () => {
  it("reads open-external and copy-text", () => {
    expect(parseWorkerMessage({ t: "open-external", id: 3, url: "https://a.dev" })).toEqual({ t: "open-external", id: 3, url: "https://a.dev" });
    expect(parseWorkerMessage({ t: "open-external", id: 1.5, url: "https://a.dev" })).toBeNull();
    expect(parseWorkerMessage({ t: "open-external", id: 3 })).toBeNull();
    expect(parseWorkerMessage({ t: "copy-text", id: 4, text: "hi" })).toEqual({ t: "copy-text", id: 4, text: "hi" });
    expect(parseWorkerMessage({ t: "copy-text", id: 4, text: 7 })).toEqual({ t: "copy-text", id: 4, text: null });
  });

  it("answers each with a result of its id: refused without a press, done within one the view was told", async () => {
    const worker = new FakeWorker();
    let current: Event | undefined;
    const open = vi.fn(() => Promise.resolve("tauri" as const));
    const writeText = vi.fn(() => Promise.resolve());
    const rt = new ViewRuntime(
      {
        load: () => Promise.resolve("// view"), spawn: () => worker, call: () => Promise.resolve(null), setTimer: () => 1, clearTimer: () => undefined, later: () => undefined,
        acts: { grant: () => ["clipboard.write"], open, clipboard: () => ({ writeText }), currentEvent: () => current },
      },
      { slot: "shell.tab", context: {} },
    );
    await rt.start();
    worker.emit({ t: "mutations", records: [{ op: "insert", parent: "~", index: 0, node: { id: "b", kind: "element", tag: "ui-button", props: {}, events: ["press"], children: [{ id: "t", kind: "text", data: "Open" }] } }] });
    worker.posted = [];
    const flush = () => new Promise((r) => setTimeout(r, 0));

    worker.emit({ t: "open-external", id: 1, url: "https://example.com" });
    await flush();
    expect(worker.posted).toContainEqual({ t: "result", id: 1, ok: false, error: { code: "no-gesture", message: expect.any(String) as string } });

    current = press();
    rt.event("b", "press");
    current = undefined;
    worker.emit({ t: "open-external", id: 2, url: "https://example.com" });
    worker.emit({ t: "copy-text", id: 3, text: "pid 42" });
    await flush();
    expect(worker.posted).toContainEqual({ t: "result", id: 2, ok: true, value: null });
    expect(worker.posted).toContainEqual({ t: "result", id: 3, ok: true, value: null });
    expect(open).toHaveBeenCalledWith("https://example.com/");
    expect(writeText).toHaveBeenCalledWith("pid 42");
  });
});

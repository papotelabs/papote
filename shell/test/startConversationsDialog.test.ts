// @vitest-environment jsdom
// A view's `conversation.start` (state/conversationStart.ts, ui/cards/StartConversationsDialog.tsx):
// the server prepares the list, the shell's card shows what it kept and signs it with the plugin's
// name; Start sends the token and answers what started, Cancel and Escape decline.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const h = vi.hoisted(() => ({
  requests: [] as { method: string; params: unknown }[],
  refuse: null as Error | null,
  startRefuse: null as Error | null,
  cancelRefuse: false,
  /** While set, `conversation.start` waits for it. */
  startGate: null as Promise<void> | null,
  /** While set, `conversation.startPrepare` waits for it. */
  prepareGate: null as Promise<void> | null,
}));

vi.mock("../src/state/client", () => ({
  // Whatever else the card's imports listen to (`onPluginEvent`…) hears nothing; `request` is the server.
  connection: new Proxy({
    request: (method: string, params: { conversations?: { agent: string; task: string; title?: string }[] }) => {
      h.requests.push({ method, params });
      if (method === "conversation.startPrepare") {
        if (h.refuse !== null) return Promise.reject(h.refuse);
        const prepared = { token: "tok_1", conversations: (params.conversations ?? []).map((c) => ({ agent: c.agent, title: c.title ?? "Made title", task: c.task.trim() })) };
        return h.prepareGate === null ? Promise.resolve(prepared) : h.prepareGate.then(() => prepared);
      }
      if (method === "conversation.start") {
        const answer = h.startRefuse === null ? { started: [{ id: "c_1", title: "Fix" }] } : null;
        const settled = h.startRefuse === null ? Promise.resolve(answer) : Promise.reject(h.startRefuse);
        return h.startGate === null ? settled : h.startGate.then(() => settled);
      }
      return h.cancelRefuse ? Promise.reject(new Error("gone")) : Promise.resolve({});
    },
  }, { get: (target, name: string): unknown => (name === "request" ? target.request : () => () => undefined) }),
}));

const { RpcFailure } = await import("../src/api/rpc");
const { askStart } = await import("../src/state/conversationStart");
const { StartConversationsDialog, previewOf } = await import("../src/ui/cards/StartConversationsDialog");

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
  if (typeof HTMLDialogElement.prototype.showModal !== "function") {
    HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
    HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; };
  }
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  h.requests.length = 0;
  h.refuse = null;
  h.startRefuse = null;
  h.cancelRefuse = false;
  h.startGate = null;
  h.prepareGate = null;
});

const flush = () => new Promise((r) => setTimeout(r, 0));
const dialog = () => document.querySelector<HTMLDialogElement>('[data-dialog="start-conversations"]');
const press = (action: string) => { document.querySelector<HTMLButtonElement>(`[data-action="${action}"]`)?.click(); };
const method = (name: string) => h.requests.filter((r) => r.method === name);

function draw() {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(StartConversationsDialog, {}), host);
}

const long = Array.from({ length: 6 }, (_, i) => `line ${i + 1}`).join("\n");
const list = [{ agent: "rust.writer", task: "Fix the build", title: "Fix" }, { agent: "assistant", task: long }];

describe("the start card", () => {
  it("lists what the server kept, signed with the plugin's name, nothing started before Start", async () => {
    draw();
    expect(dialog()?.open).toBe(false);
    const started = askStart("dev", "qa", "QA", list);
    await flush();
    expect(h.requests[0]).toEqual({ method: "conversation.startPrepare", params: { workspace: "dev", plugin: "qa", conversations: list } });
    expect(dialog()?.open).toBe(true);
    expect(dialog()?.textContent).toContain("QA wants to start 2 conversations");
    expect(dialog()?.querySelector("[data-start-signed]")?.textContent).toContain("QA");
    const entries = [...document.querySelectorAll("[data-start-entry]")];
    expect(entries.map((e) => e.querySelector("[data-start-title]")?.textContent)).toEqual(["Fix", "Made title"]);
    expect(entries.map((e) => e.querySelector("[data-start-agent]")?.textContent)).toEqual(["rust.writer", "assistant"]);
    expect(dialog()?.querySelector("[data-start-note]")?.textContent).toContain("folder of its own");
    expect(document.querySelector('[data-action="start-confirm"]')?.textContent).toBe("Start 2 conversations");
    expect(method("conversation.start")).toHaveLength(0);
    press("start-confirm");
    await started;
  });

  it("expands a long task to the whole of it", async () => {
    draw();
    const started = askStart("dev", "qa", "QA", list);
    await flush();
    const task = () => document.querySelectorAll("[data-start-task]")[1]?.textContent ?? "";
    expect(task()).not.toContain("line 4");
    expect(document.querySelectorAll('[data-action="start-toggle-task"]')).toHaveLength(1);
    press("start-toggle-task");
    expect(task()).toContain("line 6");
    press("start-toggle-task");
    expect(task()).not.toContain("line 6");
    press("start-confirm");
    await started;
  });

  it("shows a task's line breaks as real newlines, in the preview and in the whole task, never as \\u{000A}", async () => {
    const task = "You are qa.tester. Run this QA scenario now.\nRun id: r1\n\nScenario: x";
    draw();
    const started = askStart("dev", "qa", "QA", [{ agent: "qa.tester", task, title: "QA r1" }]);
    await flush();
    const el = () => document.querySelector("[data-start-task]") as HTMLElement;
    const texts = () => [...el().childNodes].filter((n) => n.nodeType === Node.TEXT_NODE).map((n) => n.textContent ?? "").join("");
    expect(texts()).toContain("Run id: r1\n");
    expect(el().textContent).not.toContain("\\u{000A}");
    expect(el().textContent).not.toContain("Scenario");
    press("start-toggle-task");
    expect(texts()).toContain(task);
    expect(el().textContent).not.toContain("\\u{000A}");
    press("start-confirm");
    await started;
  });

  it("still shows a bidi control in a task escaped", async () => {
    draw();
    const started = askStart("dev", "qa", "QA", [{ agent: "qa.tester", task: "open run\u202Eexe.txt\nnext", title: "T" }]);
    await flush();
    const shown = document.querySelector("[data-start-task]")?.textContent ?? "";
    expect(shown).toContain("run\\u{202E}exe.txt\nnext");
    expect(shown).not.toContain("\u202E");
    press("start-confirm");
    await started;
  });

  it("Start sends the token and answers what started, in the singular for one", async () => {
    draw();
    const started = askStart("dev", "qa", "QA", [list[0] as (typeof list)[number]]);
    await flush();
    expect(dialog()?.textContent).toContain("QA wants to start 1 conversation");
    expect(document.querySelector('[data-action="start-confirm"]')?.textContent).toBe("Start 1 conversation");
    press("start-confirm");
    await expect(started).resolves.toEqual({ started: [{ id: "c_1", title: "Fix" }] });
    expect(method("conversation.start")[0]?.params).toEqual({ workspace: "dev", plugin: "qa", token: "tok_1" });
    await flush();
    expect(dialog()?.open).toBe(false);
  });

  it("Cancel and Escape drop the list and decline, even when the cancel call fails", async () => {
    draw();
    const cancelled = askStart("dev", "qa", "QA", list);
    await flush();
    press("start-cancel");
    await expect(cancelled).rejects.toMatchObject({ code: "declined" });
    expect(method("conversation.startCancel")[0]?.params).toEqual({ workspace: "dev", plugin: "qa", token: "tok_1" });
    expect(method("conversation.start")).toHaveLength(0);
    await flush();
    expect(dialog()?.open).toBe(false);

    h.cancelRefuse = true;
    const escaped = askStart("dev", "qa", "QA", list);
    await flush();
    dialog()?.dispatchEvent(new Event("cancel", { cancelable: true }));
    await expect(escaped).rejects.toMatchObject({ code: "declined" });
    expect(method("conversation.startCancel")).toHaveLength(2);
  });

  it("passes a refusal to prepare and one of start back as they are", async () => {
    draw();
    h.refuse = new RpcFailure({ code: -32602, message: "no agent" });
    await expect(askStart("dev", "qa", "QA", list)).rejects.toMatchObject({ code: -32602, message: "no agent" });
    expect(dialog()?.open).toBe(false);
    h.refuse = null;
    h.startRefuse = new RpcFailure({ code: -32001, message: "expired" });
    const started = askStart("dev", "qa", "QA", list);
    await flush();
    press("start-confirm");
    await expect(started).rejects.toMatchObject({ code: -32001, message: "expired" });
    await flush();
    expect(dialog()?.open).toBe(false);
  });

  it("refuses a second card of the same view while one waits, and queues another view's", async () => {
    draw();
    const first = askStart("dev", "qa", "QA", list);
    await expect(askStart("dev", "qa", "QA", list)).rejects.toMatchObject({ code: "invalid" });
    const other = askStart("dev", "runner", "Runner", [list[0] as (typeof list)[number]]);
    await flush();
    expect(dialog()?.textContent).toContain("QA wants to start 2 conversations");
    press("start-confirm");
    await first;
    await flush();
    expect(dialog()?.textContent).toContain("Runner wants to start 1 conversation");
    press("start-cancel");
    await expect(other).rejects.toMatchObject({ code: "declined" });
  });

  it("ignores a click on the backdrop, and describes the dialog by its signed line, Cancel first in focus", async () => {
    draw();
    const asked = askStart("dev", "qa", "QA", list);
    await flush();
    const box = dialog() as HTMLDialogElement;
    box.dispatchEvent(new Event("pointerdown", { bubbles: true }));
    box.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    expect(method("conversation.startCancel")).toHaveLength(0);
    expect(box.open).toBe(true);
    expect(box.getAttribute("aria-describedby")).toBe(box.querySelector("[data-start-signed]")?.id);
    expect(document.querySelector('[data-action="start-cancel"]')?.hasAttribute("autofocus")).toBe(true);
    press("start-cancel");
    await expect(asked).rejects.toMatchObject({ code: "declined" });
  });

  it("while Start is pending, a second Start, Cancel and Escape do nothing", async () => {
    draw();
    let release = () => { /* set below */ };
    h.startGate = new Promise<void>((r) => { release = r; });
    const started = askStart("dev", "qa", "QA", list);
    await flush();
    press("start-confirm");
    press("start-confirm");
    press("start-cancel");
    dialog()?.dispatchEvent(new Event("cancel", { cancelable: true }));
    await flush();
    expect(method("conversation.start")).toHaveLength(1);
    expect(method("conversation.startCancel")).toHaveLength(0);
    expect(dialog()?.open).toBe(true);
    release();
    await expect(started).resolves.toEqual({ started: [{ id: "c_1", title: "Fix" }] });
    await flush();
    expect(dialog()?.open).toBe(false);
  });
});

describe("a view that ends", () => {
  it("withdraws its open card, drops the list and rejects, and a remount is not busy", async () => {
    draw();
    const control = new AbortController();
    const asked = askStart("dev", "qa", "QA", list, control.signal);
    await flush();
    expect(dialog()?.open).toBe(true);
    control.abort();
    await expect(asked).rejects.toMatchObject({ code: "declined" });
    expect(method("conversation.startCancel")[0]?.params).toEqual({ workspace: "dev", plugin: "qa", token: "tok_1" });
    await flush();
    expect(dialog()?.open).toBe(false);
    const again = askStart("dev", "qa", "QA", list);
    await flush();
    expect(dialog()?.open).toBe(true);
    press("start-cancel");
    await expect(again).rejects.toMatchObject({ code: "declined" });
  });

  it("withdraws a queued card without disturbing the open one", async () => {
    draw();
    const first = askStart("dev", "qa", "QA", list);
    const control = new AbortController();
    const queued = askStart("dev", "runner", "Runner", list, control.signal);
    await flush();
    control.abort();
    await expect(queued).rejects.toMatchObject({ code: "declined" });
    expect(dialog()?.textContent).toContain("QA wants to start");
    expect(method("conversation.startCancel")).toHaveLength(1);
    press("start-confirm");
    await first;
    await flush();
    expect(dialog()?.open).toBe(false);
  });

  it("drops a list whose prepare answers after the end, with no card", async () => {
    draw();
    let release = () => { /* set below */ };
    h.prepareGate = new Promise<void>((r) => { release = r; });
    const control = new AbortController();
    const asked = askStart("dev", "qa", "QA", list, control.signal);
    control.abort();
    await expect(asked).rejects.toMatchObject({ code: "declined" });
    // The key is free at once: a remount is not busy.
    h.prepareGate = null;
    const again = askStart("dev", "qa", "QA", list);
    await flush();
    press("start-cancel");
    await expect(again).rejects.toMatchObject({ code: "declined" });
    release();
    await flush();
    expect(method("conversation.startCancel")).toHaveLength(2);
    expect(dialog()?.open).toBe(false);
  });

  it("refuses an ask whose signal is already aborted, and ignores an end while Start is sending", async () => {
    draw();
    const done = new AbortController();
    done.abort();
    await expect(askStart("dev", "qa", "QA", list, done.signal)).rejects.toMatchObject({ code: "declined" });
    expect(h.requests).toHaveLength(0);
    let release = () => { /* set below */ };
    h.startGate = new Promise<void>((r) => { release = r; });
    const control = new AbortController();
    const asked = askStart("dev", "qa", "QA", list, control.signal);
    await flush();
    press("start-confirm");
    control.abort();
    await expect(asked).rejects.toMatchObject({ code: "declined" });
    expect(method("conversation.startCancel")).toHaveLength(0);
    release();
    await flush();
    expect(dialog()?.open).toBe(false);
    const again = askStart("dev", "qa", "QA", list);
    await flush();
    press("start-cancel");
    await expect(again).rejects.toMatchObject({ code: "declined" });
  });

  it("cuts a long task for its preview", () => {
    expect(previewOf("short")).toEqual({ text: "short", more: false });
    expect(previewOf(long).more).toBe(true);
    expect(previewOf("x".repeat(500))).toEqual({ text: "x".repeat(280), more: true });
  });
});

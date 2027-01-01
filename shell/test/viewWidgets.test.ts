// The pieces behind the components of Files' piece 6 (wiki: Remote rendering, "What the Files UI
// needs"): which key a press is, where an overlay goes, the tree's parent and child rules and
// the shell-owned props, and a view's toasts from the worker to the toast list and back.

import { describe, expect, it } from "vitest";
import { matchKeys, parseKey, type KeyPress } from "../src/plugins/keys";
import { place, placeBeside, placementOf } from "../src/plugins/placement";
import { parseWorkerMessage } from "../src/plugins/protocol";
import { ViewRuntime } from "../src/plugins/runtime";
import { ViewTree } from "../src/plugins/tree";
import { createToastList, TOAST_ACTION_MS, TOAST_CHAR_MS, TOAST_MAX_MS, TOAST_MS, type ToastTimers } from "../src/state/toastList";
import { FakeWorker } from "./fakes";

const press = (key: string, mods: Partial<KeyPress> = {}): KeyPress => ({
  key, code: "", ctrlKey: false, shiftKey: false, altKey: false, metaKey: false, ...mods,
});

describe("keys", () => {
  it("reads modifiers and names, Mod as Ctrl or ⌘", () => {
    expect(parseKey("Mod+Enter", false)).toEqual({ key: "enter", ctrl: true, shift: false, alt: false, meta: false });
    expect(parseKey("Mod+Enter", true)).toEqual({ key: "enter", ctrl: false, shift: false, alt: false, meta: true });
    expect(parseKey("Shift+Esc", false)?.key).toBe("escape");
    expect(parseKey("Hyper+A", false)).toBeNull();
    expect(parseKey("Ctrl+", false)).toBeNull();
  });

  it("answers the entry as written, only with the exact modifiers", () => {
    const keys = ["F2", "Delete", "Mod+Enter"];
    expect(matchKeys(keys, press("F2"), false)).toBe("F2");
    expect(matchKeys(keys, press("Enter", { ctrlKey: true }), false)).toBe("Mod+Enter");
    expect(matchKeys(keys, press("Enter", { metaKey: true }), true)).toBe("Mod+Enter");
    expect(matchKeys(keys, press("Enter"), false)).toBeNull();
    expect(matchKeys(keys, press("F2", { shiftKey: true }), false)).toBeNull();
    expect(matchKeys(keys, press("Delete", { altKey: true }), false)).toBeNull();
  });

  it("matches a letter or digit by its place when Shift changes what it types", () => {
    expect(matchKeys(["Shift+A"], press("A", { shiftKey: true, code: "KeyA" }), false)).toBe("Shift+A");
    expect(matchKeys(["Ctrl+Shift+1"], press("!", { ctrlKey: true, shiftKey: true, code: "Digit1" }), false)).toBe("Ctrl+Shift+1");
  });

  it("never gives a node the palette's or Settings' key, and ignores what is not a list of text", () => {
    expect(matchKeys(["Mod+K"], press("k", { ctrlKey: true }), false)).toBeNull();
    expect(matchKeys(["Mod+,"], press(",", { metaKey: true }), true)).toBeNull();
    expect(matchKeys(["Mod+Shift+K"], press("K", { ctrlKey: true, shiftKey: true, code: "KeyK" }), false)).toBe("Mod+Shift+K");
    expect(matchKeys("F2", press("F2"), false)).toBeNull();
    expect(matchKeys([3, null, "F2"], press("F2"), false)).toBe("F2");
  });
});

describe("placement", () => {
  const view = { width: 1000, height: 800 };
  const size = { width: 200, height: 100 };
  const anchor = { left: 100, top: 100, width: 80, height: 30 };

  it("puts the overlay below the anchor, at its start or its end", () => {
    expect(place(anchor, size, view, "bottom-start")).toEqual({ left: 100, top: 134 });
    expect(place(anchor, size, view, "bottom-end")).toEqual({ left: 8, top: 134 });
  });

  it("turns to the other side when the asked one has no room", () => {
    const low = { left: 100, top: 750, width: 80, height: 30 };
    expect(place(low, size, view, "bottom-start").top).toBe(646);
    expect(place(anchor, size, view, "top-start").top).toBe(134);
    const right = { left: 900, top: 100, width: 80, height: 30 };
    expect(place(right, size, view, "right-start").left).toBe(696);
  });

  it("keeps the overlay inside the window", () => {
    const edge = { left: 950, top: 10, width: 20, height: 20 };
    expect(place(edge, size, view, "bottom-start")).toEqual({ left: 792, top: 34 });
  });

  it("fits a tall overlay beside its anchor, never over it nor the top bar, capped to the room", () => {
    const tall = { width: 200, height: 900 };
    const bar = { ...view, top: 40 };
    expect(placeBeside(anchor, tall, bar, "start")).toEqual({ left: 100, top: 134, maxHeight: 658 });
    const low = { left: 100, top: 600, width: 80, height: 30 };
    expect(placeBeside(low, tall, bar, "end")).toEqual({ left: 8, top: 44, maxHeight: 552 });
    // One that fits below stays there, though above has more room.
    expect(placeBeside(low, size, bar, "start")).toEqual({ left: 100, top: 634, maxHeight: 158 });
  });

  it("reads a placement prop, falling back on anything else", () => {
    expect(placementOf("left-start")).toBe("left-start");
    expect(placementOf("middle")).toBe("bottom-start");
  });
});

const el = (id: string, tag: string, children: unknown[] = [], props: Record<string, unknown> = {}) => ({ id, kind: "element", tag, props, events: [], children });

describe("ViewTree: parents and children", () => {
  it("keeps a tab in a tab strip and a menu item in a menu", () => {
    const tree = new ViewTree();
    const refusals = tree.apply([
      { op: "insert", parent: "~", index: 0, node: el("tabs", "ui-tabs", [el("t1", "ui-tab", [], { key: "a", label: "a.rs" })], { label: "Open files" }) },
      { op: "insert", parent: "~", index: 1, node: el("lost", "ui-tab", [], { key: "b", label: "b" }) },
      { op: "insert", parent: "tabs", index: 1, node: el("b1", "ui-button") },
      { op: "insert", parent: "tabs", index: 1, node: { id: "txt", kind: "text", data: "x" } },
      { op: "insert", parent: "~", index: 1, node: el("m", "ui-menu", [el("i1", "ui-menu-item", [], { label: "Open" }), el("d", "ui-divider")], { label: "File" }) },
      { op: "insert", parent: "~", index: 2, node: el("stray", "ui-stack", [el("i2", "ui-menu-item", [], { label: "Rename" })]) },
    ]);
    expect(refusals.map((r) => [r.code, r.node])).toEqual([
      ["bad-node", "lost"],
      ["bad-node", "b1"],
      ["bad-node", "txt"],
      ["bad-node", "i2"],
    ]);
    expect(tree.rootChildren).toEqual(["tabs", "m"]);
    // A refused subtree leaves nothing behind.
    expect(tree.nodes.stray).toBeUndefined();
  });

  it("lets the shell set what it shows at once, which the view may set back", () => {
    const tree = new ViewTree();
    tree.apply([{ op: "insert", parent: "~", index: 0, node: el("s", "ui-select", [], { label: "Mode", options: [], value: "a" }) }]);
    tree.local("s", "value", "b");
    expect(tree.nodes.s).toMatchObject({ props: { value: "b" } });
    tree.apply([{ op: "prop", id: "s", name: "value", value: "a" }]);
    expect(tree.nodes.s).toMatchObject({ props: { value: "a" } });
    tree.local("~", "open", true);
    expect(tree.nodes["~"]).toMatchObject({ props: {} });
  });
});

describe("parseWorkerMessage: toast", () => {
  it("keeps what it can read, cutting long text, and drops an action it could not answer", () => {
    expect(parseWorkerMessage({ t: "toast", id: "d1", text: " Deleted a.txt ", tone: "warning", action: { label: "Undo" }, timeoutMs: 8000 })).toEqual({
      t: "toast", id: "d1", text: "Deleted a.txt", tone: "warning", action: { label: "Undo" }, timeoutMs: 8000,
    });
    expect(parseWorkerMessage({ t: "toast", text: "x", action: { label: "Undo" } })).toEqual({ t: "toast", text: "x" });
    expect(parseWorkerMessage({ t: "toast", id: "a", text: "x", tone: "loud", timeoutMs: Infinity, action: { label: "  " } })).toEqual({ t: "toast", id: "a", text: "x" });
    expect(parseWorkerMessage({ t: "toast", text: "y".repeat(600) })).toMatchObject({ text: "y".repeat(600) });
    expect(parseWorkerMessage({ t: "toast", text: "y".repeat(601) })).toMatchObject({ text: `${"y".repeat(599)}…` });
    // Cut before an emoji, never through it.
    expect(parseWorkerMessage({ t: "toast", text: `${"y".repeat(598)}\u{1F600}!!` })).toMatchObject({ text: `${"y".repeat(598)}…` });
    expect(parseWorkerMessage({ t: "toast", id: "z".repeat(65), text: "x" })).toEqual({ t: "toast", text: "x" });
  });

  it("drops a toast without text", () => {
    expect(parseWorkerMessage({ t: "toast", text: "   " })).toBeNull();
    expect(parseWorkerMessage({ t: "toast", text: 4 })).toBeNull();
  });
});

/** Timers the test moves by hand. */
function fakeTimers() {
  let now = 0;
  let next = 1;
  const pending = new Map<number, { at: number; fn: () => void }>();
  const timers: ToastTimers = {
    set: (fn, ms) => { const id = next++; pending.set(id, { at: now + ms, fn }); return id; },
    clear: (handle) => { pending.delete(handle as number); },
    now: () => now,
  };
  const advance = (ms: number) => {
    now += ms;
    for (const [id, t] of [...pending]) if (t.at <= now) { pending.delete(id); t.fn(); }
  };
  return { timers, advance, pending };
}

describe("createToastList: a view's toasts", () => {
  const texts = (list: ReturnType<typeof createToastList>) => list.list.map((t) => (t.kind === "view" ? t.view.text : t.kind === "bell" ? t.bell.entry.title : t.app.title));

  it("goes after 6 s, 10 s with an action, and the view's own time kept in bounds", () => {
    const { timers, advance } = fakeTimers();
    const list = createToastList(3, timers);
    const owner = {};
    list.pushView(owner, null, "Files", { text: "plain" }, null);
    list.pushView(owner, "u", "Files", { text: "undo", action: { label: "Undo" } }, () => undefined);
    list.pushView(owner, null, "Files", { text: "long", timeoutMs: 999_999 }, null);
    advance(TOAST_MS);
    expect(texts(list)).toEqual(["undo", "long"]);
    advance(TOAST_ACTION_MS - TOAST_MS);
    expect(texts(list)).toEqual(["long"]);
    advance(TOAST_MAX_MS - TOAST_ACTION_MS);
    expect(texts(list)).toEqual([]);
  });

  it("stays 10 s with a cause (its Investigate), and long enough to read a long text", () => {
    const { timers, advance } = fakeTimers();
    const list = createToastList(3, timers);
    list.pushView({}, null, "Git", { text: "failed", tone: "danger", cause: "exit 1" }, null);
    list.pushView({}, null, "Git", { text: "x".repeat(400) }, null);
    advance(TOAST_ACTION_MS - 1);
    expect(texts(list)).toHaveLength(2);
    advance(1);
    expect(texts(list)).toEqual(["x".repeat(400)]);
    advance(400 * TOAST_CHAR_MS - TOAST_ACTION_MS);
    expect(texts(list)).toEqual([]);
  });

  it("runs the action once and closes the toast; the same owner and id replace it", () => {
    const { timers } = fakeTimers();
    const list = createToastList(3, timers);
    const owner = {};
    let runs = 0;
    list.pushView(owner, "d", "Files", { text: "Deleted a", action: { label: "Undo" } }, () => { runs++; });
    list.pushView({}, "d", "Git", { text: "other view" }, null);
    const id = list.pushView(owner, "d", "Files", { text: "Deleted b", action: { label: "Undo" } }, () => { runs += 10; });
    expect(texts(list)).toEqual(["other view", "Deleted b"]);
    list.act(id);
    list.act(id);
    expect(runs).toBe(10);
    expect(texts(list)).toEqual(["other view"]);
  });

  it("stops its time while held, and drops a view's action toasts when the view ends", () => {
    const { timers, advance } = fakeTimers();
    const list = createToastList(3, timers);
    const owner = {};
    const id = list.pushView(owner, null, "Files", { text: "held" }, null);
    advance(4000);
    list.hold(id, true);
    advance(60_000);
    expect(texts(list)).toEqual(["held"]);
    list.hold(id, false);
    advance(1999);
    expect(texts(list)).toEqual(["held"]);
    advance(1);
    expect(texts(list)).toEqual([]);
    list.pushView(owner, "a", "Files", { text: "with action", action: { label: "Undo" } }, () => undefined);
    list.pushView(owner, null, "Files", { text: "without" }, null);
    list.endOwner(owner);
    expect(texts(list)).toEqual(["without"]);
  });

  it("keeps a fixed toast's time going while held: its action's window closes regardless", () => {
    const { timers, advance } = fakeTimers();
    const list = createToastList(3, timers);
    const id = list.pushView({}, "delete:c_1", "Papote", { text: "Conversation deleted", action: { label: "Undo" }, timeoutMs: 10_000 }, () => undefined, { fixed: true });
    advance(4000);
    list.hold(id, true);
    advance(5999);
    expect(texts(list)).toEqual(["Conversation deleted"]);
    advance(1);
    expect(texts(list)).toEqual([]);
  });

  it("shows no action button when there is nothing to run, and clears timers of toasts pushed out", () => {
    const { timers, pending } = fakeTimers();
    const list = createToastList(1, timers);
    list.pushView({}, null, "Files", { text: "a", action: { label: "Undo" } }, null);
    expect(list.list[0]).toMatchObject({ kind: "view", view: { action: null } });
    list.pushView({}, null, "Files", { text: "b" }, null);
    expect(pending.size).toBe(1);
  });
});

describe("ViewRuntime: toasts", () => {
  async function running(toasts: { toast: unknown; act: (() => void) | null }[], ended: { n: number }) {
    const worker = new FakeWorker();
    const rt = new ViewRuntime(
      {
        load: () => Promise.resolve(""),
        spawn: () => worker,
        call: () => Promise.resolve(null),
        setTimer: () => 1,
        clearTimer: () => undefined,
        later: () => undefined,
        toast: (toast, act) => { toasts.push({ toast, act }); },
        endToasts: () => { ended.n += 1; },
      },
      { slot: "shell.tab", context: { tab: "files" } },
    );
    await rt.start();
    return { rt, worker };
  }

  it("passes a toast on, and tells the view when its action is pressed", async () => {
    const toasts: { toast: unknown; act: (() => void) | null }[] = [];
    const { worker } = await running(toasts, { n: 0 });
    worker.emit({ t: "toast", id: "d1", text: "Deleted", action: { label: "Undo" } });
    worker.emit({ t: "toast", text: "Saved" });
    expect(toasts.map((t) => t.toast)).toEqual([
      { t: "toast", id: "d1", text: "Deleted", action: { label: "Undo" } },
      { t: "toast", text: "Saved" },
    ]);
    expect(toasts[1]?.act).toBeNull();
    toasts[0]?.act?.();
    expect(worker.posted.at(-1)).toEqual({ t: "toast-action", id: "d1" });
  });

  it("ends the view's toasts when it is disposed or fails", async () => {
    const ended = { n: 0 };
    const a = await running([], ended);
    a.rt.dispose();
    const b = await running([], ended);
    b.rt.fail("boom");
    expect(ended.n).toBe(2);
  });
});

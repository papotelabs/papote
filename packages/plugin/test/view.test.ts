import { describe, expect, expectTypeOf, it, vi } from "vitest";
import { COMPONENTS, type ComponentEvents, type ComponentProps, type Tag } from "../src/components";
import { MAX_MARKDOWN_TEXT, type MarkdownLinkPayload, type MarkdownScroll } from "../src/markdown";
import type { InitMessage } from "../src/protocol";
import { CallError, createView } from "../src/view/view";
import { fakePort } from "./fakePort";

const init: InitMessage = {
  t: "init", api: 1, slot: "conversation.card", context: { id: "c1", kind: "dice", data: { total: 7 } },
  theme: { mode: "light", tokens: {} }, locale: "en", size: "regular",
};

/** Lets pending promise callbacks run. */
const settle = () => new Promise((r) => setTimeout(r, 0));

describe("building nodes and records", () => {
  it("makes nodes with fresh ids, strings and numbers as text, and listened events from handlers", () => {
    const { port } = fakePort();
    const v = createView(port);
    const button = v.el("ui-button", { tone: "primary" }, ["Roll", 2], { press: () => undefined });
    expect(button).toEqual({
      id: "n3", kind: "element", tag: "ui-button", props: { tone: "primary" }, events: ["press"],
      children: [{ id: "n1", kind: "text", data: "Roll" }, { id: "n2", kind: "text", data: "2" }],
    });
    expect(v.el("ui-divider")).toMatchObject({ props: {}, events: [], children: [] });
  });

  it("makes the four records, with ROOT_ID or an element as parent, null to clear a prop and seq on a value", () => {
    const { port } = fakePort();
    const v = createView(port);
    const t = v.text("…");
    const list = v.el("ui-stack", { gap: 1 });
    const field = v.el("ui-text-field", { label: "Name" });
    expect(v.insert("~", 0, list)).toEqual({ op: "insert", parent: "~", index: 0, node: list });
    expect(v.insert(list, 0, t)).toEqual({ op: "insert", parent: list.id, index: 0, node: t });
    expect(v.setText(t, 3)).toEqual({ op: "text", id: t.id, data: "3" });
    expect(v.remove(list, 0)).toEqual({ op: "remove", parent: list.id, index: 0 });
    expect(v.setProp(list, "gap", null)).toEqual({ op: "prop", id: list.id, name: "gap", value: null });
    expect(v.setProp(field, "value", "Ada", 4)).toEqual({ op: "prop", id: field.id, name: "value", value: "Ada", seq: 4 });
  });

  it("sends a batch in one mutations message, and nothing for an empty one", () => {
    const { port, posted } = fakePort();
    const v = createView(port);
    const t = v.text("a");
    v.send(v.insert("~", 0, t), v.setText(t, "b"));
    v.send();
    expect(posted).toEqual([{ t: "mutations", records: [{ op: "insert", parent: "~", index: 0, node: t }, { op: "text", id: t.id, data: "b" }] }]);
  });
});

describe("messages from the shell", () => {
  it("runs onInit with the context, even when init came first, and only once", () => {
    const { port, shell } = fakePort();
    const v = createView(port);
    shell(init);
    const seen = vi.fn();
    v.onInit(seen);
    shell(init);
    expect(seen).toHaveBeenCalledTimes(1);
    expect(seen).toHaveBeenCalledWith(init.context, init);
  });

  it("answers ping with pong", () => {
    const { port, posted, shell } = fakePort();
    createView(port);
    shell({ t: "ping" });
    expect(posted).toEqual([{ t: "pong" }]);
  });

  it("routes an event to its node's handler with the payload and seq", () => {
    const { port, shell } = fakePort();
    const v = createView(port);
    const typed = vi.fn();
    const pressed = vi.fn();
    const field = v.el("ui-text-field", {}, [], { input: typed });
    const button = v.el("ui-button", {}, ["Go"], { press: pressed });
    shell({ t: "event", node: field.id, name: "input", payload: { value: "Ad" }, seq: 2 });
    shell({ t: "event", node: button.id, name: "press", payload: null });
    shell({ t: "event", node: button.id, name: "other", payload: null });
    expect(typed).toHaveBeenCalledWith({ value: "Ad" }, 2);
    expect(pressed).toHaveBeenCalledWith(null, undefined);
  });

  it("stamps a value or selection set without a seq with the latest the node has had", () => {
    const { port, shell } = fakePort();
    const v = createView(port);
    const tree = v.el("ui-tree", { count: 2, label: "Files" }, [], { select: () => undefined });
    const field = v.el("ui-text-field", { label: "Name" }, [], { input: () => undefined });
    // Nothing had yet: no seq.
    expect(v.setProp(tree, "selected", ["a"])).toEqual({ op: "prop", id: tree.id, name: "selected", value: ["a"] });
    shell({ t: "event", node: tree.id, name: "select", payload: { key: "a", index: 0, via: "click", mods: { ctrl: false, shift: false, alt: false }, selected: ["a"] }, seq: 3 });
    shell({ t: "event", node: field.id, name: "input", payload: { value: "x" }, seq: 5 });
    // Set on the view's own initiative (a file opened elsewhere): the latest select it had.
    expect(v.setProp(tree, "selected", ["b"])).toMatchObject({ seq: 3 });
    expect(v.setProp(field, "value", "")).toMatchObject({ seq: 5 });
    // Answering an older event: its own seq is kept. Other props get none.
    expect(v.setProp(tree, "selected", ["c"], 2)).toMatchObject({ seq: 2 });
    expect(v.setProp(tree, "focusKey", "b")).toEqual({ op: "prop", id: tree.id, name: "focusKey", value: "b" });
  });

  it("forgets the handlers of a removed subtree", () => {
    const { port, shell } = fakePort();
    const v = createView(port);
    const pressed = vi.fn();
    const list = v.el("ui-stack");
    const row = v.el("ui-row", {}, [v.el("ui-button", {}, ["x"], { press: pressed })]);
    const button = row.children[0];
    v.insert("~", 0, list);
    v.insert(list, 0, row);
    v.remove(list, 0);
    shell({ t: "event", node: button?.id ?? "", name: "press", payload: null });
    expect(pressed).not.toHaveBeenCalled();
  });

  it("refuses to insert a removed node again, or any node of its subtree", () => {
    const v = createView(fakePort().port);
    const side = v.el("ui-stack");
    const tree = v.el("ui-tree", { label: "Files", count: 0 });
    v.insert("~", 0, side);
    v.insert(side, 0, tree);
    v.remove("~", 0);
    expect(() => v.insert("~", 0, side)).toThrow(`insert: ui-stack ${side.id} was removed; a removed node cannot be used or inserted again, build a new one`);
    expect(() => v.insert("~", 0, tree)).toThrow(`ui-tree ${tree.id} was removed`);
    expect(() => v.el("ui-row", {}, [tree])).toThrow(`el(ui-row): ui-tree ${tree.id} was removed`);
  });

  it("refuses records aimed at a removed node", () => {
    const v = createView(fakePort().port);
    const label = v.text("a");
    const field = v.el("ui-text-field", { label: "Name" });
    const editor = v.el("ui-code-editor");
    const box = v.el("ui-stack", {}, [label, field, editor]);
    v.insert("~", 0, box);
    v.remove("~", 0);
    expect(() => v.setText(label, "b")).toThrow(`setText: text ${label.id} was removed`);
    expect(() => v.setProp(field, "value", "x")).toThrow(`setProp(value): ui-text-field ${field.id} was removed`);
    expect(() => v.insert(box, 0, v.text("c"))).toThrow(`insert: ui-stack ${box.id} was removed`);
    expect(() => v.remove(box, 0)).toThrow(`remove: ui-stack ${box.id} was removed`);
    expect(() => { v.command(editor, "reveal", { line: 1 }); }).toThrow(`command(reveal): ui-code-editor ${editor.id} was removed`);
  });

  it("a fresh node built after a removal works, handlers and all", () => {
    const { port, posted, shell } = fakePort();
    const v = createView(port);
    v.insert("~", 0, v.el("ui-tree", { label: "Files", count: 0 }));
    v.remove("~", 0);
    const range = vi.fn();
    const fresh = v.el("ui-tree", { label: "Files", count: 0 }, [], { range });
    v.send(v.insert("~", 0, fresh), v.setProp(fresh, "count", 3));
    shell({ t: "event", node: fresh.id, name: "range", payload: { from: 0, to: 3 } });
    expect(posted).toEqual([{ t: "mutations", records: [
      { op: "insert", parent: "~", index: 0, node: fresh },
      { op: "prop", id: fresh.id, name: "count", value: 3 },
    ] }]);
    expect(range).toHaveBeenCalledWith({ from: 0, to: 3 }, undefined);
  });

  it("leaves nodes not yet inserted, and nodes still in place, as they were", () => {
    const v = createView(fakePort().port);
    const t = v.text("a");
    const row = v.el("ui-row", {}, [t]);
    // Records for a node built but not yet inserted are built as before.
    expect(v.setText(t, "b")).toEqual({ op: "text", id: t.id, data: "b" });
    expect(v.setProp(row, "gap", 2)).toEqual({ op: "prop", id: row.id, name: "gap", value: 2 });
    expect(v.insert(row, 1, v.text("c"))).toMatchObject({ op: "insert", parent: row.id, index: 1 });
    v.insert("~", 0, row);
    // Removing a sibling leaves the others usable.
    const other = v.el("ui-row");
    v.insert("~", 1, other);
    v.remove("~", 1);
    expect(v.setText(t, "d")).toEqual({ op: "text", id: t.id, data: "d" });
    expect(() => v.setProp(other, "gap", 1)).toThrow("was removed");
  });

  it("resolves a call with its value and rejects a failed one with a CallError", async () => {
    const { port, posted, shell } = fakePort();
    const v = createView(port);
    const ok = v.call<{ count: number }>("history");
    const bad = v.call("roll", { sides: 1 });
    expect(posted).toEqual([
      { t: "call", id: 1, handler: "history", args: {} },
      { t: "call", id: 2, handler: "roll", args: { sides: 1 } },
    ]);
    shell({ t: "result", id: 2, ok: false, error: { code: -32602, message: "sides must be at least 2" } });
    shell({ t: "result", id: 1, ok: true, value: { count: 3 } });
    await expect(ok).resolves.toEqual({ count: 3 });
    const error: unknown = await bad.catch((e: unknown) => e);
    expect(error).toBeInstanceOf(CallError);
    expect(error).toMatchObject({ code: -32602, message: "sides must be at least 2" });
  });

  it("fails the view, once, when author code throws or rejects", async () => {
    const { port, posted, shell } = fakePort();
    const v = createView(port);
    v.onInit(async () => { await Promise.resolve(); throw new Error("no data"); });
    shell(init);
    await settle();
    v.fail("again");
    expect(posted).toEqual([{ t: "error", code: "exception", message: "no data" }]);
  });

  it("runs onDispose callbacks once", () => {
    const { port, shell } = fakePort();
    const v = createView(port);
    const bye = vi.fn();
    v.onDispose(bye);
    shell({ t: "dispose" });
    shell({ t: "dispose" });
    expect(bye).toHaveBeenCalledTimes(1);
  });

  it("runs every onViewEvent handler of the view event's name, after init only", () => {
    const { port, posted, shell } = fakePort();
    const v = createView(port);
    const first = vi.fn();
    const second = vi.fn();
    const other = vi.fn();
    v.onViewEvent("rolled", first);
    v.onViewEvent("rolled", (data) => second((data as { total: number }).total));
    v.onViewEvent("cleared", other);
    shell({ t: "view-event", name: "rolled", data: { total: 1 } }); // before init: no view to reach
    shell(init);
    shell({ t: "view-event", name: "rolled", data: { total: 7 } });
    shell({ t: "view-event", name: "unheard", data: null });
    expect(first).toHaveBeenCalledTimes(1);
    expect(first).toHaveBeenCalledWith({ total: 7 });
    expect(second).toHaveBeenCalledWith(7);
    expect(other).not.toHaveBeenCalled();
    expect(posted).toEqual([]);
  });

  it("still hears a view event sent under its old tag, \"notice\"", () => {
    const { port, shell } = fakePort();
    const v = createView(port);
    const heard = vi.fn();
    v.onViewEvent("rolled", heard);
    shell(init);
    shell({ t: "notice", name: "rolled", data: 3 });
    expect(heard).toHaveBeenCalledWith(3);
  });

  it("fails the view when a view-event handler throws", async () => {
    const { port, posted, shell } = fakePort();
    const v = createView(port);
    v.onViewEvent("rolled", async () => { await Promise.resolve(); throw new Error("bad roll"); });
    shell(init);
    shell({ t: "view-event", name: "rolled", data: null });
    await settle();
    expect(posted).toEqual([{ t: "error", code: "exception", message: "bad roll" }]);
  });

  it("logs a refused record and goes on", () => {
    const { port, shell } = fakePort();
    createView(port);
    const log = vi.spyOn(console, "error").mockImplementation(() => undefined);
    shell({ t: "error", code: "bad-prop", node: "n1", message: "ui-text has no prop color." });
    expect(log).toHaveBeenCalledWith("Papote refused a change: bad-prop: ui-text has no prop color.");
    log.mockRestore();
  });
});

describe("the component list", () => {
  it("lists, as data, the props and events the types give each tag", () => {
    type Listed<T extends Tag> = (typeof COMPONENTS)[T]["props"][number];
    type Events<T extends Tag> = (typeof COMPONENTS)[T]["events"][number];
    expectTypeOf<{ [T in Tag]: Listed<T> }>().toEqualTypeOf<{ [T in Tag]: keyof ComponentProps[T] }>();
    expectTypeOf<{ [T in Tag]: Events<T> }>().toEqualTypeOf<{ [T in Tag]: keyof ComponentEvents[T] }>();
    expect(Object.keys(COMPONENTS)).toHaveLength(100);
  });

  it("has ui-browser: page, label and quality in; live and error out; no pixels either way", () => {
    expect(COMPONENTS["ui-browser"]).toEqual({ props: ["page", "label", "quality", "takeOver"], events: ["live", "held", "error"], children: false });
    expectTypeOf<ComponentProps["ui-browser"]["page"]>().toEqualTypeOf<"person" | { conversation: string } | undefined>();
    expectTypeOf<ComponentEvents["ui-browser"]["live"]>().toEqualTypeOf<{ live: boolean }>();
  });

  it("has ui-capture: open, source and handle in; done, cancel and error out; no pixels either way", () => {
    expect(COMPONENTS["ui-capture"]).toEqual({ props: ["open", "source", "handle"], events: ["done", "cancel", "error"], children: false });
    expectTypeOf<ComponentProps["ui-capture"]["source"]>().toEqualTypeOf<"auto" | "window" | undefined>();
    expectTypeOf<ComponentEvents["ui-capture"]["error"]["code"]>().toEqualTypeOf<"no-permission" | "no-gesture" | "capture-failed" | "clipboard-failed">();
    const v = createView(fakePort().port);
    const capture = v.el("ui-capture", { open: true, source: "window" }, [], {
      done: (p) => { expectTypeOf(p).toEqualTypeOf<{ copied: true }>(); },
      cancel: (p) => { expectTypeOf(p).toEqualTypeOf<{ reason: "escape" | "button" }>(); },
    });
    expect(capture.props).toEqual({ open: true, source: "window" });
  });

  it("has the file selector: a path field and the dialog alone, neither naming whose folders", () => {
    expect(COMPONENTS["ui-path-field"]).toMatchObject({ events: ["change"], children: false });
    expect(COMPONENTS["ui-file-dialog"]).toMatchObject({ events: ["change", "close"], children: false });
    for (const tag of ["ui-path-field", "ui-file-dialog"] as const) {
      expect(COMPONENTS[tag].props).toEqual(expect.arrayContaining(["mode", "value", "extensions", "writable", "start"]));
      // The scope is the view's own plugin, filled in by the shell: no prop may name one.
      expect(COMPONENTS[tag].props).not.toContain("plugin");
      expect(COMPONENTS[tag].props).not.toContain("workspace");
    }
    const v = createView(fakePort().port);
    const field = v.el("ui-path-field", { label: "Cache folder", mode: "folder" }, [], {
      change: (p) => { expectTypeOf(p).toEqualTypeOf<{ path: string }>(); },
    });
    const dialog = v.el("ui-file-dialog", { title: "Move to", mode: "folder", open: true, writable: true }, [], {
      change: (p) => { expectTypeOf(p).toEqualTypeOf<{ path: string }>(); },
    });
    expect([field.tag, dialog.tag]).toEqual(["ui-path-field", "ui-file-dialog"]);
  });

  it("has the Markdown document: text, the path its links resolve against, wikiLinks, httpLinks, scrollTo, and the link and scroll events", () => {
    expect(COMPONENTS["ui-markdown"]).toEqual({ props: ["text", "path", "wikiLinks", "httpLinks", "scrollTo"], events: ["link", "scroll"], children: false });
    expect(MAX_MARKDOWN_TEXT).toBe(524_288);
    const v = createView(fakePort().port);
    const doc = v.el("ui-markdown", { text: "# Read me\n\nSee [setup](docs/setup.md).", path: "README.md" }, [], {
      link: (p) => { expectTypeOf(p).toEqualTypeOf<MarkdownLinkPayload>(); },
      scroll: (p) => { expectTypeOf(p).toEqualTypeOf<MarkdownScroll>(); },
    });
    expect(doc.tag).toBe("ui-markdown");
    const back = v.el("ui-markdown", { text: "# Read me", scrollTo: { block: 3, top: 12, seq: 1 } });
    expect(back.tag).toBe("ui-markdown");
  });

  it("has the radio group, list box, rail and splitter, with their parent rules", () => {
    expect(COMPONENTS["ui-radio-group"]).toMatchObject({ events: ["change"], children: false });
    expect(COMPONENTS["ui-listbox"]).toMatchObject({ events: ["change", "toggle"], children: false });
    expect(COMPONENTS["ui-rail"]).toMatchObject({ events: ["select"], only: ["ui-rail-item", "ui-divider"] });
    expect(COMPONENTS["ui-rail-item"]).toMatchObject({ children: false, within: ["ui-rail"] });
    expect(COMPONENTS["ui-splitter"]).toMatchObject({ events: ["change"], children: true });
    expect(COMPONENTS["ui-chip"].props).toEqual(expect.arrayContaining(["caret", "size"]));
    expect(COMPONENTS["ui-checkbox"].props).toEqual(expect.arrayContaining(["detail", "badge"]));
  });

  it("has a row that justifies its items: start, between or end", () => {
    expect(COMPONENTS["ui-row"].props).toContain("justify");
    expectTypeOf<ComponentProps["ui-row"]["justify"]>().toEqualTypeOf<"start" | "between" | "end" | undefined>();
    const v = createView(fakePort().port);
    const row = v.el("ui-row", { justify: "between", wrap: true }, [v.el("ui-text", {}, ["README.md"]), v.el("ui-button", {}, ["Save"])]);
    expect(row.props).toMatchObject({ justify: "between", wrap: true });
  });

  it("has an inset on a stack and a row: pad, padInline, padBlock on the gap scale", () => {
    for (const tag of ["ui-stack", "ui-row"] as const) expect(COMPONENTS[tag].props).toEqual(expect.arrayContaining(["pad", "padInline", "padBlock"]));
    expectTypeOf<ComponentProps["ui-row"]["pad"]>().toEqualTypeOf<0 | 1 | 2 | 3 | 4 | 5 | 6 | undefined>();
    expectTypeOf<ComponentProps["ui-stack"]["padInline"]>().toEqualTypeOf<ComponentProps["ui-stack"]["gap"]>();
    const v = createView(fakePort().port);
    const head = v.el("ui-row", { justify: "between", padInline: 3, padBlock: 2 }, [v.el("ui-text", {}, ["README.md"])]);
    expect(head.props).toMatchObject({ padInline: 3, padBlock: 2 });
    expect(v.el("ui-stack", { pad: 4 }).props).toMatchObject({ pad: 4 });
  });

  it("types a view's nodes of the new components", () => {
    const v = createView(fakePort().port);
    const pick = v.el("ui-listbox", { label: "Workspace", options: [{ value: "dev", label: "dev", icon: "folder", detail: "with its plugins" }] }, [], {
      change: (p) => { expectTypeOf(p).toEqualTypeOf<{ value: string }>(); },
    });
    const rail = v.el("ui-rail", { label: "Panes", side: "end" }, [v.el("ui-rail-item", { key: "files", label: "Files", icon: "folder", pressed: true })], {
      select: (p) => { expectTypeOf(p).toEqualTypeOf<{ key: string }>(); },
    });
    const split = v.el("ui-splitter", { label: "Resize", value: 30 }, [], { change: (p) => { expectTypeOf(p).toEqualTypeOf<{ value: number }>(); } });
    expect([pick.tag, rail.tag, split.tag]).toEqual(["ui-listbox", "ui-rail", "ui-splitter"]);
    expect(rail.events).toEqual(["select"]);
  });
});

describe("toasts", () => {
  it("sends a toast with a fresh id, and runs its action once when the shell says it was pressed", () => {
    const { port, posted, shell } = fakePort();
    const view = createView(port);
    const undo = vi.fn();
    const id = view.toast("Deleted a.txt", { tone: "warning", action: { label: "Undo", run: undo } });
    expect(posted).toEqual([{ t: "toast", id, text: "Deleted a.txt", tone: "warning", action: { label: "Undo" } }]);
    shell({ t: "toast-action", id });
    shell({ t: "toast-action", id });
    expect(undo).toHaveBeenCalledTimes(1);
  });

  it("replaces a toast by id, dropping the old action, and ignores an unknown id", () => {
    const { port, posted, shell } = fakePort();
    const view = createView(port);
    const first = vi.fn();
    view.toast("One", { id: "t", action: { label: "Undo", run: first } });
    view.toast("Two", { id: "t", timeoutMs: 3000 });
    expect(posted[1]).toEqual({ t: "toast", id: "t", text: "Two", timeoutMs: 3000 });
    shell({ t: "toast-action", id: "t" });
    shell({ t: "toast-action", id: "nope" });
    expect(first).not.toHaveBeenCalled();
  });

  it("fails the view when an action throws", () => {
    const { port, posted, shell } = fakePort();
    const view = createView(port);
    const id = view.toast("x", { action: { label: "Undo", run: () => { throw new Error("boom"); } } });
    shell({ t: "toast-action", id });
    expect(posted.at(-1)).toEqual({ t: "error", code: "exception", message: "boom" });
  });
});

describe("a repeated init: size, theme and locale", () => {
  const dark = { mode: "dark" as const, tokens: { "--bg": "#111" } };

  it("has no environment before init, then the first init's", () => {
    const { port, shell } = fakePort();
    const v = createView(port);
    expect(v.environment()).toBeNull();
    shell(init);
    expect(v.environment()).toEqual({ size: "regular", theme: init.theme, locale: "en", worktree: null });
  });

  it("does not run onInit again, keeps the nodes, and tells what changed", () => {
    const { port, posted, shell } = fakePort();
    const v = createView(port);
    const started = vi.fn();
    const changes = vi.fn();
    v.onInit(started);
    v.onEnvironmentChange(changes);
    shell(init);
    const t = v.text("kept");
    v.send(v.insert("~", 0, t));
    shell({ ...init, size: "compact" });
    shell({ ...init, size: "compact", theme: dark, locale: "fr" });
    expect(started).toHaveBeenCalledTimes(1);
    expect(changes.mock.calls).toEqual([
      [{ size: "compact", theme: init.theme, locale: "en", worktree: null }, ["size"]],
      [{ size: "compact", theme: dark, locale: "fr", worktree: null }, ["theme", "locale"]],
    ]);
    expect(v.environment()).toEqual({ size: "compact", theme: dark, locale: "fr", worktree: null });
    // Records built before still address the same nodes: the view was not remounted.
    v.send(v.setText(t, "still here"));
    expect(posted.at(-1)).toEqual({ t: "mutations", records: [{ op: "text", id: t.id, data: "still here" }] });
  });

  it("runs every handler in order, and none for a repeat that changes nothing", () => {
    const { port, shell } = fakePort();
    const v = createView(port);
    const order: string[] = [];
    v.onEnvironmentChange(() => { order.push("a"); });
    v.onEnvironmentChange(() => { order.push("b"); });
    shell(init);
    shell({ ...init, theme: { mode: "light", tokens: {} } });
    expect(order).toEqual([]);
    shell({ ...init, size: "wide" });
    expect(order).toEqual(["a", "b"]);
  });

  it("keeps the first context, slot and api, and ignores fields of the wrong shape", () => {
    const { port, shell } = fakePort();
    const v = createView(port);
    const started = vi.fn();
    const changes = vi.fn();
    v.onEnvironmentChange(changes);
    shell(init);
    shell({ ...init, context: { id: "other" }, slot: "shell.tab", size: "huge" as never, theme: { mode: "dim" } as never, locale: 3 as never });
    expect(changes).not.toHaveBeenCalled();
    shell({ ...init, size: "compact" });
    v.onInit(started);
    expect(started).toHaveBeenCalledWith(init.context, { ...init, size: "compact" });
  });

  it("fails the view when a handler throws, and tells nothing after dispose", () => {
    const { port, posted, shell } = fakePort();
    const v = createView(port);
    const changes = vi.fn(() => { throw new Error("no layout"); });
    v.onEnvironmentChange(changes);
    shell(init);
    shell({ ...init, size: "compact" });
    expect(posted).toContainEqual({ t: "error", code: "exception", message: "no layout" });
    shell({ t: "dispose" });
    shell({ ...init, size: "wide" });
    expect(changes).toHaveBeenCalledTimes(1);
  });
});

describe("the address: context and navigate", () => {
  const tabInit: InitMessage = { ...init, slot: "shell.tab", context: { tab: "files", path: [], query: {} } };

  it("runs onContext for each later context, and keeps the latest", () => {
    const { port, shell } = fakePort();
    const v = createView(port);
    const seen = vi.fn();
    v.onContext(seen);
    shell({ t: "context", context: { tab: "files", path: ["early"], query: {} } });
    expect(seen).not.toHaveBeenCalled();
    shell(tabInit);
    expect(v.context()).toEqual(tabInit.context);
    const next = { tab: "files", path: ["src", "a.rs"], query: { line: "3" } };
    shell({ t: "context", context: next });
    expect(seen).toHaveBeenCalledWith(next);
    expect(v.context()).toEqual(next);
  });

  it("posts navigate with what was given only", () => {
    const { port, posted } = fakePort();
    const v = createView(port);
    v.navigate({ path: ["a.rs"], query: { line: "2" }, replace: true });
    v.navigate({ route: "/w/dev/wiki" });
    expect(posted).toEqual([
      { t: "navigate", path: ["a.rs"], query: { line: "2" }, replace: true },
      { t: "navigate", route: "/w/dev/wiki" },
    ]);
  });
});

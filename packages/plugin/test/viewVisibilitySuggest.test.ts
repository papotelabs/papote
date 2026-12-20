import { describe, expect, it, vi } from "vitest";
import { SUGGEST_MAX, type InitMessage } from "../src/protocol";
import { createView } from "../src/view/view";
import { fakePort } from "./fakePort";

const init: InitMessage = {
  t: "init", api: 1, slot: "shell.tab", context: { tab: "t", path: [], query: {} },
  theme: { mode: "light", tokens: {} }, locale: "en", size: "regular",
};

describe("focus", () => {
  it("runs the handlers on each focus after init, and none before init or after dispose", () => {
    const { port, shell } = fakePort();
    const v = createView(port);
    const seen = vi.fn();
    v.onFocus(seen);
    shell({ t: "focus" });
    shell(init);
    shell({ t: "focus" });
    shell({ t: "focus" });
    expect(seen).toHaveBeenCalledTimes(2);
    shell({ t: "dispose" });
    shell({ t: "focus" });
    expect(seen).toHaveBeenCalledTimes(2);
  });
});

describe("hidden and visible", () => {
  it("is visible until told otherwise, and runs the handlers on each change only", () => {
    const { port, shell } = fakePort();
    const v = createView(port);
    const seen = vi.fn();
    v.onVisibilityChange(seen);
    expect(v.visible()).toBe(true);
    shell(init);
    shell({ t: "hidden" });
    expect(v.visible()).toBe(false);
    shell({ t: "hidden" });
    shell({ t: "visible" });
    expect(v.visible()).toBe(true);
    expect(seen.mock.calls).toEqual([[false], [true]]);
  });

  it("ignores them before init and after dispose", () => {
    const { port, shell } = fakePort();
    const v = createView(port);
    const seen = vi.fn();
    v.onVisibilityChange(seen);
    shell({ t: "hidden" });
    expect(v.visible()).toBe(true);
    shell(init);
    shell({ t: "dispose" });
    shell({ t: "hidden" });
    expect(seen).not.toHaveBeenCalled();
  });

  it("fails the view when a handler throws", () => {
    const { port, shell, posted } = fakePort();
    const v = createView(port);
    v.onVisibilityChange(() => { throw new Error("boom"); });
    shell(init);
    shell({ t: "hidden" });
    expect(posted).toContainEqual({ t: "error", code: "exception", message: "boom" });
  });

  it("still sends records while hidden", () => {
    const { port, shell, posted } = fakePort();
    const v = createView(port);
    shell(init);
    shell({ t: "hidden" });
    const t = v.text("a");
    v.send(v.insert("~", 0, t));
    expect(posted.at(-1)).toMatchObject({ t: "mutations" });
  });
});

describe("suggest", () => {
  it("answers an input's seq with the items, keeping only their fields and the first SUGGEST_MAX", () => {
    const { port, shell, posted } = fakePort();
    const v = createView(port);
    const field = v.el("ui-text-field", { label: "Page" }, [], {
      input: (payload, seq) => {
        const value = payload.value;
        const many = Array.from({ length: SUGGEST_MAX + 5 }, (_, i) => ({ value: `${value}${i}` }));
        v.suggest(field, seq ?? 0, [{ value: "wiki", label: "Wiki", detail: "page", extra: 1 } as never, ...many]);
      },
    });
    v.send(v.insert("~", 0, field));
    shell(init);
    shell({ t: "event", node: field.id, name: "input", payload: { value: "w" }, seq: 3 });
    const answer = posted.at(-1) as { t: string; node: string; seq: number; items: unknown[] };
    expect(answer).toMatchObject({ t: "suggest", node: field.id, seq: 3 });
    expect(answer.items).toHaveLength(SUGGEST_MAX);
    expect(answer.items[0]).toEqual({ value: "wiki", label: "Wiki", detail: "page" });
    expect(answer.items[1]).toEqual({ value: "w0" });
  });

  it("hears the person's pick as an event with its seq, stamping a later value with it", () => {
    const { port, shell } = fakePort();
    const v = createView(port);
    const picked = vi.fn();
    const field = v.el("ui-text-field", {}, [], { input: () => undefined, pick: picked });
    v.send(v.insert("~", 0, field));
    shell(init);
    shell({ t: "event", node: field.id, name: "pick", payload: { value: "wiki" }, seq: 5 });
    expect(picked).toHaveBeenCalledWith({ value: "wiki" }, 5);
    expect(v.setProp(field, "value", "wiki/")).toMatchObject({ seq: 5 });
  });

  it("refuses to suggest for a removed field", () => {
    const { port } = fakePort();
    const v = createView(port);
    const field = v.el("ui-text-field");
    v.insert("~", 0, field);
    v.remove("~", 0);
    expect(() => { v.suggest(field, 1, []); }).toThrow(/was removed/);
  });
});

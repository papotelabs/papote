// `view.state` (viewState.ts, view/state.ts): what the view checks before it sends, the messages it
// sends, and how the shell's `result` settles them.

import { describe, expect, it } from "vitest";
import { VIEW_STATE_KEYS_MAX, VIEW_STATE_VALUE_MAX_BYTES, isViewStateKey, stateGetProblem, stateSetProblem } from "../src/viewState";
import { createView } from "../src/view/view";
import { fakePort } from "./fakePort";

const init = { t: "init", api: 1, slot: "shell.tab", context: { tab: "t", path: [], query: {} }, theme: { mode: "light", tokens: {} }, locale: "en", size: "regular" } as const;

function started() {
  const { port, posted, shell } = fakePort();
  const v = createView(port);
  shell(init);
  return { v, posted, shell };
}

describe("view state checks", () => {
  it("takes 1 to 64 characters of [A-Za-z0-9._-] as a key", () => {
    for (const key of ["a", "sort.column", "group_open-2", "x".repeat(64)]) expect(isViewStateKey(key)).toBe(true);
    for (const key of ["", "x".repeat(65), "a b", "a/b", "é", 3, null]) expect(isViewStateKey(key)).toBe(false);
  });

  it("refuses a value that is no JSON or over 16 KiB, and takes null", () => {
    expect(stateSetProblem("k", null)).toBeNull();
    expect(stateSetProblem("k", { a: [1, "x"] })).toBeNull();
    expect(stateSetProblem("k", undefined)).toMatch(/JSON/);
    expect(stateSetProblem("k", () => 1)).toMatch(/JSON/);
    expect(stateSetProblem("k", "x".repeat(VIEW_STATE_VALUE_MAX_BYTES))).toMatch(/bytes/);
    expect(stateSetProblem("bad key", 1)).toMatch(/key/);
  });

  it("refuses more keys than the core keeps, or a bad one", () => {
    expect(stateGetProblem(undefined)).toBeNull();
    expect(stateGetProblem(["a", "b"])).toBeNull();
    expect(stateGetProblem(Array.from({ length: VIEW_STATE_KEYS_MAX + 1 }, (_, i) => `k${i}`))).not.toBeNull();
    expect(stateGetProblem(["ok", "not ok"])).not.toBeNull();
  });
});

describe("view.state", () => {
  it("refuses a bad key or value before sending anything", async () => {
    const { v, posted } = started();
    const before = posted.length;
    await expect(v.state.get("a b")).rejects.toMatchObject({ code: "invalid" });
    await expect(v.state.getAll(["ok", ""])).rejects.toMatchObject({ code: "invalid" });
    await expect(v.state.set("k", undefined)).rejects.toMatchObject({ code: "invalid" });
    expect(posted).toHaveLength(before);
  });

  it("gets one key and reads it from the shell's values; absent is undefined", async () => {
    const { v, posted, shell } = started();
    const got = v.state.get<{ column: string }>("sort");
    expect(posted.at(-1)).toEqual({ t: "state-get", id: 1, keys: ["sort"] });
    shell({ t: "result", id: 1, ok: true, value: { values: { sort: { column: "name" } } } });
    await expect(got).resolves.toEqual({ column: "name" });
    const none = v.state.get("filter");
    shell({ t: "result", id: 2, ok: true, value: { values: {} } });
    await expect(none).resolves.toBeUndefined();
  });

  it("gets every key without `keys`, and refuses an answer with no values", async () => {
    const { v, posted, shell } = started();
    const all = v.state.getAll();
    expect(posted.at(-1)).toEqual({ t: "state-get", id: 1 });
    shell({ t: "result", id: 1, ok: true, value: { values: { a: 1, b: [true] } } });
    await expect(all).resolves.toEqual({ a: 1, b: [true] });
    const odd = v.state.getAll();
    shell({ t: "result", id: 2, ok: true, value: null });
    await expect(odd).rejects.toMatchObject({ code: "invalid" });
  });

  it("sets a value as its JSON, null removing it, and rejects with the core's refusal", async () => {
    const { v, posted, shell } = started();
    const at = new Date(Date.UTC(2026, 0, 2));
    const set = v.state.set("seen", { at, skip: undefined });
    expect(posted.at(-1)).toEqual({ t: "state-set", id: 1, key: "seen", value: { at: "2026-01-02T00:00:00.000Z" } });
    shell({ t: "result", id: 1, ok: true, value: null });
    await expect(set).resolves.toBeUndefined();
    const removed = v.state.set("seen", null);
    expect(posted.at(-1)).toEqual({ t: "state-set", id: 2, key: "seen", value: null });
    shell({ t: "result", id: 2, ok: false, error: { code: -32602, message: "at most 200 keys" } });
    await expect(removed).rejects.toMatchObject({ code: -32602, message: "at most 200 keys" });
  });
});

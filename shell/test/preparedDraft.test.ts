// The editor's draft (state/preparedDraft.ts): what the core renders for a template not saved yet,
// the samples that keep a live check to the template's own faults, and the check that asks after a
// pause and drops an answer that is out of date.

import type { PreparedPreset } from "@bindings/PreparedPreset";
import type { PreparedRenderResult } from "@bindings/PreparedRenderResult";
import type { PreparedRunParams } from "@bindings/PreparedRunParams";
import { createRoot, createSignal } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { CHECK_DELAY_MS, checkParams, createDraftCheck, draftOf, draftPlaces, draftPreset, faultOf } from "../src/state/preparedDraft";
import { formOf } from "../src/state/preparedSettings";

const plugin = { id: "files.explain", plugin: "files", places: ["files.tree-row"] } as unknown as PreparedPreset;

describe("the draft", () => {
  it("keeps a plugin's places and takes the form's for an own preset", () => {
    const form = { ...formOf(null), places: ["start", "new-menu"] };
    expect(draftPlaces(form, null)).toEqual(["start", "new-menu"]);
    expect(draftPlaces(form, plugin)).toEqual(["files.tree-row"]);
    expect(draftOf({ ...form, prompt: "x" }, null)).toEqual({ prompt: "x", inputs: [], places: ["start", "new-menu"] });
  });

  it("samples the facts and env the template names, and each required input left empty", () => {
    const form = {
      ...formOf(null),
      prompt: "{{ fact.path }} {{ env.TOKEN_X }} {{ input.a }} {{ input.b }} {{ input.c }} {{ input.d }}",
      inputs: [
        { name: "a", type: "text" as const, required: true },
        { name: "b", type: "list" as const, required: true },
        { name: "c", type: "text" as const, default: "kept" },
        { name: "d", type: "bool" as const, required: true },
      ],
    };
    const params = checkParams("dev", form, null);
    expect(params).toMatchObject({
      workspace: "dev",
      place: "start",
      facts: { path: "‹path›", workspace: "dev", plugin: "own" },
      env: { TOKEN_X: "‹TOKEN_X›" },
      inputs: { a: "‹a›", b: ["‹b›"], c: "kept", d: false },
    });
    expect(params.preset).toBeUndefined();
    expect(checkParams("dev", { ...form, places: [] }, null).place).toBe("");
  });

  it("makes the preset the Start dialog shows: the form's name, inputs and setup", () => {
    const form = { ...formOf(null), title: " Ask ", agent: "claude", places: ["new-menu"] };
    expect(draftPreset(form, null)).toMatchObject({ title: "Ask", plugin: "own", place: "new-menu", choice: { agent: "claude" }, needsDialog: true });
    expect(draftPreset({ ...form, title: "" }, plugin)).toMatchObject({ title: "‹draft›", id: "files.explain", plugin: "files" });
  });
});

describe("what a failed render says", () => {
  it("is a fault with its line, from the core or from the message", () => {
    expect(faultOf({ status: "failed", line: 3, message: "boom" })).toEqual({ line: 3, message: "boom" });
    expect(faultOf({ status: "failed", message: "syntax error at line 4" })).toEqual({ line: 4, message: "syntax error at line 4" });
    expect(faultOf({ status: "failed", message: "boom" })).toEqual({ line: null, message: "boom" });
  });

  it("is none for a rendering or a missing env value", () => {
    expect(faultOf({ status: "rendered", text: "", env: [], papote: {}, inputs: [] })).toBeNull();
    expect(faultOf({ status: "failed", message: "not set", missingEnv: ["A"] })).toBeNull();
  });
});

describe("the live check", () => {
  beforeEach(() => { vi.useFakeTimers(); });
  afterEach(() => { vi.useRealTimers(); });

  const params = (prompt: string): PreparedRunParams => ({ workspace: "dev", draft: { prompt, places: ["start"] }, place: "start" });

  it("asks after the pause, once for several changes, and says the fault", async () => {
    const asked: string[] = [];
    const render = (p: PreparedRunParams): Promise<PreparedRenderResult> => {
      asked.push(p.draft?.prompt ?? "");
      return Promise.resolve(p.draft?.prompt === "bad" ? { status: "failed", line: 1, message: "boom" } : { status: "rendered", text: "", env: [], papote: {}, inputs: [] });
    };
    await createRoot(async (dispose) => {
      const [current, setCurrent] = createSignal<PreparedRunParams | null>(params("a"));
      const check = createDraftCheck(current, render);
      // The effect starts when the root's first step ends.
      await Promise.resolve();
      expect(check.checking()).toBe(true);
      setCurrent(params("ab"));
      setCurrent(params("bad"));
      await vi.advanceTimersByTimeAsync(CHECK_DELAY_MS - 1);
      expect(asked).toEqual([]);
      await vi.advanceTimersByTimeAsync(1);
      expect(asked).toEqual(["bad"]);
      expect(check.fault()).toEqual({ line: 1, message: "boom" });
      expect(check.checking()).toBe(false);
      setCurrent(null);
      expect(check.fault()).toBeNull();
      dispose();
    });
  });

  it("drops an answer that is out of date, and a refused request is no fault", async () => {
    const pending: ((a: PreparedRenderResult) => void)[] = [];
    let refuse = false;
    const render = (): Promise<PreparedRenderResult> => (refuse
      ? Promise.reject(new Error("offline"))
      : new Promise((resolve) => { pending.push(resolve); }));
    await createRoot(async (dispose) => {
      const [current, setCurrent] = createSignal<PreparedRunParams | null>(params("a"));
      const check = createDraftCheck(current, render, 10);
      await vi.advanceTimersByTimeAsync(10);
      setCurrent(params("b"));
      pending[0]?.({ status: "failed", message: "old" });
      await vi.advanceTimersByTimeAsync(0);
      expect(check.fault()).toBeNull();
      expect(check.checking()).toBe(true);
      refuse = true;
      setCurrent(params("c"));
      await vi.advanceTimersByTimeAsync(10);
      expect(check.fault()).toBeNull();
      expect(check.checking()).toBe(false);
      dispose();
    });
  });
});

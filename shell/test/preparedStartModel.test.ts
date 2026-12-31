// The Start dialog's state (ui/prepared/startModel.ts): the inputs' values as the core takes them,
// the preview asked at once then once typing rests, a late answer never replacing a newer one,
// Start on only for the values shown, `expect` and `at` sent, `changed` rendered again, a second
// press while starting ignored, the one-off env values sent and kept listed.

import type { PresetInput } from "@bindings/PresetInput";
import { createRoot } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { PreparedRenderResult, PreparedRunParams, PreparedStartResult } from "../src/api/preparedWire";
import { RpcFailure, codes } from "../src/api/rpc";
import type { StartDialogRequest } from "../src/state/preparedDialog";
import { RENDER_DEBOUNCE_MS, createStartModel, initialValue, isEmpty, labelOf, paramsOf, setupReplacedLines, setupUsed, wireValue, type StartDeps, type StartModel } from "../src/ui/prepared/startModel";
import { presetFixture } from "./preparedFixtures";

const INPUTS: PresetInput[] = [
  { name: "ticket", label: "Ticket", type: "text", required: true },
  { name: "depth", type: "choice", choices: ["quick", "full"], default: "full" },
  { name: "urgent", type: "bool", default: true },
  { name: "files", type: "list", default: ["a.rs", "b.rs"] },
  { name: "notes", type: "multi" },
];

const request = (over: Partial<StartDialogRequest> = {}): StartDialogRequest => ({
  workspace: "dev",
  place: "new-menu",
  facts: {},
  preset: presetFixture("own.1", { inputs: INPUTS, places: ["new-menu"] }),
  ...over,
});

const rendered = (text: string, over: Partial<Extract<PreparedRenderResult, { status: "rendered" }>> = {}): PreparedRenderResult => ({
  status: "rendered", text, env: [], papote: {}, inputs: [], parts: [{ text }], at: "2026-12-31T09:00:00Z", missingInputs: [], ...over,
});

interface Deferred<T> { promise: Promise<T>; resolve: (v: T) => void; reject: (e: unknown) => void }
function deferred<T>(): Deferred<T> {
  let resolve!: (v: T) => void;
  let reject!: (e: unknown) => void;
  const promise = new Promise<T>((res, rej) => { resolve = res; reject = rej; });
  return { promise, resolve, reject };
}

let renders: { params: PreparedRunParams; answer: Deferred<PreparedRenderResult> }[];
let starts: { params: PreparedRunParams; answer: Deferred<PreparedStartResult> }[];
let opened: [string, string][];
let lost: [string, string][];
let done: number;
let dispose: (() => void) | undefined;

const deps: StartDeps = {
  render: (params) => { const answer = deferred<PreparedRenderResult>(); renders.push({ params, answer }); return answer.promise; },
  start: (params) => { const answer = deferred<PreparedStartResult>(); starts.push({ params, answer }); return answer.promise; },
  opened: (c, w) => { opened.push([c, w]); },
  lost: (c, w) => { lost.push([c, w]); },
};

function model(req: StartDialogRequest = request()): StartModel {
  return createRoot((d) => {
    dispose = d;
    return createStartModel(req, deps, () => { done += 1; });
  });
}

const settle = () => vi.advanceTimersByTimeAsync(0);

beforeEach(() => {
  vi.useFakeTimers();
  renders = [];
  starts = [];
  opened = [];
  lost = [];
  done = 0;
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  vi.useRealTimers();
});

describe("the inputs' values", () => {
  it("start at their defaults and go to the core by type", () => {
    const [ticket, depth, urgent, files, notes] = INPUTS as [PresetInput, PresetInput, PresetInput, PresetInput, PresetInput];
    expect([ticket, depth, urgent, files, notes].map(initialValue)).toEqual(["", "full", true, "a.rs\nb.rs", ""]);
    expect(initialValue({ name: "b", type: "bool" })).toBe(false);
    expect(wireValue(files, "x\n\n  \r\ny\r\n")).toEqual(["x", "y"]);
    expect(wireValue(urgent, undefined)).toBe(false);
    expect(wireValue(notes, undefined)).toBe("");
    expect(isEmpty(ticket, "  ")).toBe(true);
    expect(isEmpty(files, "\n\n")).toBe(true);
    expect(isEmpty(urgent, false)).toBe(false);
    expect(labelOf(ticket)).toBe("Ticket");
    expect(labelOf(notes)).toBe("notes");
  });

  it("make the params: the preset or the draft, the selection and file, the one-off env values typed", () => {
    const values = { ticket: "PAP-1", depth: "full", urgent: false, files: "a\nb", notes: "" };
    expect(paramsOf(request({ selection: "sel", file: "a.rs" }), values, { A: "1", B: "" })).toEqual({
      workspace: "dev", place: "new-menu", facts: {}, preset: "own.1",
      inputs: { ticket: "PAP-1", depth: "full", urgent: false, files: ["a", "b"], notes: "" },
      selection: "sel", file: "a.rs", env: { A: "1" },
    });
    const draft = { title: "Draft", inputs: [{ name: "x", type: "text" as const }] };
    const fresh = paramsOf(request({ draft, preset: presetFixture("own.1", { id: "" }) }), {}, {});
    expect(fresh).toEqual({ workspace: "dev", place: "new-menu", facts: {}, draft, inputs: { x: "" } });
  });
});

describe("the preview", () => {
  it("is asked at once, then once typing rests", async () => {
    const m = model();
    expect(renders).toHaveLength(1);
    m.setValue("ticket", "P");
    m.setValue("ticket", "PA");
    await vi.advanceTimersByTimeAsync(RENDER_DEBOUNCE_MS - 1);
    expect(renders).toHaveLength(1);
    await vi.advanceTimersByTimeAsync(1);
    expect(renders).toHaveLength(2);
    expect(renders[1]?.params.inputs).toMatchObject({ ticket: "PA" });
  });

  it("keeps the first render's instant for the next ones", async () => {
    const m = model();
    renders[0]?.answer.resolve(rendered("one", { at: "T0" }));
    await settle();
    m.setValue("ticket", "x");
    await vi.advanceTimersByTimeAsync(RENDER_DEBOUNCE_MS);
    expect(renders[0]?.params.at).toBeUndefined();
    expect(renders[1]?.params.at).toBe("T0");
  });

  it("never lets a late answer replace a newer one", async () => {
    const m = model();
    m.setValue("ticket", "new");
    await vi.advanceTimersByTimeAsync(RENDER_DEBOUNCE_MS);
    renders[1]?.answer.resolve(rendered("newer"));
    await settle();
    renders[0]?.answer.resolve(rendered("older"));
    await settle();
    expect(m.shown()?.result).toMatchObject({ text: "newer" });
  });

  it("says a failed request on the error line", async () => {
    const m = model();
    renders[0]?.answer.reject(new Error("offline"));
    await settle();
    expect(m.error()).toBe("offline");
    expect(m.shown()).toBeNull();
    expect(m.canStart()).toBe(false);
  });
});

describe("Start", () => {
  async function ready(): Promise<StartModel> {
    const m = model();
    m.setValue("ticket", "PAP-482");
    await vi.advanceTimersByTimeAsync(RENDER_DEBOUNCE_MS);
    renders.at(-1)?.answer.resolve(rendered("Review PAP-482", { at: "T1" }));
    await settle();
    return m;
  }

  it("is off while a required input is empty, while rendering, and for values not yet shown", async () => {
    const m = model();
    renders[0]?.answer.resolve(rendered("Review", { missingInputs: ["ticket"] }));
    await settle();
    expect(m.emptyRequired()).toEqual(["Ticket"]);
    expect(m.canStart()).toBe(false);
    dispose?.();
    const r = await ready();
    expect(r.canStart()).toBe(true);
    r.setValue("notes", "more");
    expect(r.canStart()).toBe(false);
  });

  it("sends the shown text and instant, opens the conversation, then closes; a second press does nothing", async () => {
    const onStarted = vi.fn();
    dispose?.();
    const m = createRoot((d) => { dispose = d; return createStartModel(request({ onStarted }), deps, () => { done += 1; }); });
    m.setValue("ticket", "PAP-482");
    await vi.advanceTimersByTimeAsync(RENDER_DEBOUNCE_MS);
    renders.at(-1)?.answer.resolve(rendered("Review PAP-482", { at: "T1" }));
    await settle();
    m.start();
    m.start();
    expect(starts).toHaveLength(1);
    expect(starts[0]?.params).toMatchObject({ preset: "own.1", expect: "Review PAP-482", at: "T1", inputs: { ticket: "PAP-482" } });
    expect(m.starting()).toBe(true);
    starts[0]?.answer.resolve({ status: "started", conversation: "c_9" });
    await settle();
    expect(done).toBe(1);
    expect(opened).toEqual([["c_9", "dev"]]);
    expect(onStarted).toHaveBeenCalledTimes(1);
  });

  it("renders again on `changed`, says so, and sends nothing", async () => {
    const m = await ready();
    m.start();
    starts[0]?.answer.resolve({ status: "changed" });
    await settle();
    expect(m.changed()).toBe(true);
    expect(m.starting()).toBe(false);
    expect(opened).toEqual([]);
    const again = renders.at(-1);
    expect(again?.params.at).toBeUndefined();
    again?.answer.resolve(rendered("Review PAP-482 on main", { at: "T2" }));
    await settle();
    expect(m.canStart()).toBe(true);
    m.start();
    expect(starts[1]?.params).toMatchObject({ expect: "Review PAP-482 on main", at: "T2" });
  });

  it("says a failed start and can be pressed again", async () => {
    const m = await ready();
    m.start();
    starts[0]?.answer.reject(new RpcFailure({ code: codes.conflict, message: "refused" }));
    await settle();
    expect(m.error()).toBe("refused");
    expect(m.unknown()).toBe(false);
    expect(m.canStart()).toBe(true);
  });

  it.each([codes.disconnected, codes.timeout])("stays off after code %i: the message may have been sent", async (code) => {
    const m = await ready();
    m.start();
    starts[0]?.answer.reject(new RpcFailure({ code, message: "lost" }));
    await settle();
    expect(m.unknown()).toBe(true);
    expect(m.starting()).toBe(false);
    expect(m.canStart()).toBe(false);
    m.start();
    expect(starts).toHaveLength(1);
  });

  it("says a start answered after the dialog was dropped, and closes nothing", async () => {
    const m = await ready();
    m.start();
    dispose?.();
    dispose = undefined;
    starts[0]?.answer.resolve({ status: "started", conversation: "c_late" });
    await settle();
    expect(lost).toEqual([["c_late", "dev"]]);
    expect(opened).toEqual([]);
    expect(done).toBe(0);
  });

  it("never starts in Test start", async () => {
    const m = model(request({ draft: { title: "Draft" } }));
    renders[0]?.answer.resolve(rendered("x"));
    await settle();
    m.setValue("ticket", "a");
    await vi.advanceTimersByTimeAsync(RENDER_DEBOUNCE_MS);
    renders.at(-1)?.answer.resolve(rendered("x a"));
    await settle();
    expect(m.canStart()).toBe(false);
    m.start();
    expect(starts).toEqual([]);
  });
});

describe("a failed render request", () => {
  it("offers Retry, which asks again at once and clears the line once answered", async () => {
    const m = model();
    renders[0]?.answer.reject(new Error("offline"));
    await settle();
    expect(m.renderFailed()).toBe(true);
    m.retry();
    expect(renders).toHaveLength(2);
    renders[1]?.answer.resolve(rendered("back"));
    await settle();
    expect(m.renderFailed()).toBe(false);
    expect(m.error()).toBeNull();
    expect(m.shown()?.result).toMatchObject({ text: "back" });
  });
});

describe("a value the server refuses (-32602)", () => {
  const refusal = () => new RpcFailure({ code: codes.invalidParams, message: "input \"ticket\": no conversation c_1 in this workspace" });

  it("from a render: names its input, offers no Retry, and clears once newer values render", async () => {
    const m = model();
    renders[0]?.answer.reject(refusal());
    await settle();
    expect(m.error()).toContain("no conversation c_1");
    expect(m.renderFailed()).toBe(false);
    expect(m.inputFault()).toEqual({ name: "ticket", message: "no conversation c_1 in this workspace" });
    expect(m.canStart()).toBe(false);
    m.setValue("ticket", "PAP-2");
    await vi.advanceTimersByTimeAsync(RENDER_DEBOUNCE_MS);
    renders[1]?.answer.resolve(rendered("ok"));
    await settle();
    expect(m.error()).toBeNull();
    expect(m.inputFault()).toBeNull();
    expect(m.canStart()).toBe(true);
  });

  it("from a start: said, and the preview asked again so Start stays off", async () => {
    const m = model();
    m.setValue("ticket", "PAP-482");
    await vi.advanceTimersByTimeAsync(RENDER_DEBOUNCE_MS);
    renders.at(-1)?.answer.resolve(rendered("Review", { at: "T1" }));
    await settle();
    m.start();
    const before = renders.length;
    starts[0]?.answer.reject(refusal());
    await settle();
    expect(m.inputFault()?.name).toBe("ticket");
    expect(renders).toHaveLength(before + 1);
    expect(m.canStart()).toBe(false);
    renders.at(-1)?.answer.reject(refusal());
    await settle();
    expect(m.canStart()).toBe(false);
    expect(m.error()).toContain("no conversation c_1");
  });
});

describe("the setup the start gets", () => {
  const missing = [{ field: "agent" as const, value: "reviewer" }, { field: "model" as const, value: "opus" }];
  it("leaves out what the workspace lacks, and says each in the note's words", () => {
    const choice = { agent: "reviewer", provider: "claude", model: "opus" };
    expect(setupUsed(choice, missing)).toEqual({ provider: "claude" });
    expect(setupUsed(undefined, missing)).toBeUndefined();
    expect(setupReplacedLines(choice, missing)).toEqual([
      "Agent reviewer is not in this workspace: the workspace's default is used.",
      "Model opus is not offered here: the workspace's default is used.",
    ]);
    // A draft that names another value keeps it: only the very value missing is left out.
    expect(setupUsed({ agent: "writer" }, missing)).toEqual({ agent: "writer" });
    expect(setupReplacedLines({ agent: "writer" }, missing)).toEqual([]);
  });
});

describe("a missing env variable", () => {
  it("is listed, its one-off value sent, and its field stays for the dialog's life", async () => {
    const m = model();
    renders[0]?.answer.resolve({ status: "failed", line: 1, message: "env.GITHUB_USER is undefined", missingEnv: ["GITHUB_USER"], missingInputs: [], parts: [] });
    await settle();
    expect(m.missingEnv()).toEqual(["GITHUB_USER"]);
    m.setEnv("GITHUB_USER", "sb");
    await vi.advanceTimersByTimeAsync(RENDER_DEBOUNCE_MS);
    expect(renders[1]?.params.env).toEqual({ GITHUB_USER: "sb" });
    renders[1]?.answer.resolve(rendered("Hi sb"));
    await settle();
    expect(m.missingEnv()).toEqual(["GITHUB_USER"]);
    m.setEnv("GITHUB_USER", "");
    expect(m.missingEnv()).toEqual(["GITHUB_USER"]);
    await vi.advanceTimersByTimeAsync(RENDER_DEBOUNCE_MS);
    renders[2]?.answer.resolve(rendered("Hi {{ env.GITHUB_USER | default('x') }}"));
    await settle();
    expect(m.missingEnv()).toEqual(["GITHUB_USER"]);
  });
});

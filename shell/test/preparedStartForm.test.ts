// The Start dialog's state (state/preparedForm.ts) and its pure parts: the inputs' values, the
// marked sources, the env rows. The preview is `prepared.render` asked again after a pause; Start
// stays off while a required input is empty, an env value is missing or the render failed.

import type { PreparedPreset } from "@bindings/PreparedPreset";
import type { PreparedRenderResult } from "@bindings/PreparedRenderResult";
import type { PreparedRunParams } from "@bindings/PreparedRunParams";
import type { PresetInput } from "@bindings/PresetInput";
import { createRoot } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { PREVIEW_DELAY_MS, createStartForm, paramsOf, type StartDeps, type StartForm, type StartRequest } from "../src/state/preparedForm";
import { emptyRequired, initialValues, inputLabel, listFromText, wireInputs } from "../src/state/preparedInputs";
import { envRows, markSources, marksOf } from "../src/state/preparedSources";

const INPUTS: PresetInput[] = [
  { name: "ticket", label: "Ticket", type: "text", required: true, default: "PAP-1" },
  { name: "depth", type: "choice", choices: ["quick", "full"], default: "full" },
  { name: "urgent", type: "bool", default: true },
  { name: "files", type: "list", default: ["a.ts", "b.ts"] },
  { name: "notes", type: "multi" },
];

describe("inputs", () => {
  it("starts from the defaults, empty where there is none", () => {
    expect(initialValues(INPUTS)).toEqual({ ticket: "PAP-1", depth: "full", urgent: true, files: "a.ts\nb.ts", notes: "" });
    expect(initialValues([{ name: "x", type: "bool" }])).toEqual({ x: false });
  });

  it("gives the core a string, a boolean or a list, blank lines dropped", () => {
    expect(wireInputs(INPUTS, { ticket: "T", depth: "quick", urgent: false, files: " a \n\n b\r\n", notes: "n" }))
      .toEqual({ ticket: "T", depth: "quick", urgent: false, files: ["a", "b"], notes: "n" });
    expect(wireInputs(INPUTS, {})).toEqual({ ticket: "PAP-1", depth: "full", urgent: true, files: ["a.ts", "b.ts"], notes: "" });
    expect(listFromText("")).toEqual([]);
  });

  it("names the required inputs left empty; a yes/no is never empty", () => {
    const required: PresetInput[] = [{ name: "a", type: "text", required: true }, { name: "b", type: "list", required: true }, { name: "c", type: "bool", required: true }, { name: "d", type: "text" }];
    expect(emptyRequired(required, { a: "  ", b: "\n", c: false, d: "" })).toEqual(["a", "b"]);
    expect(emptyRequired(required, { a: "x", b: "y", c: false })).toEqual([]);
  });

  it("labels an input by its label, else its name", () => {
    expect(inputLabel(INPUTS[0] as PresetInput)).toBe("Ticket");
    expect(inputLabel({ name: "depth", type: "text", label: " " })).toBe("depth");
  });
});

describe("sources", () => {
  it("marks each known value in the text, the longest first, and leaves the rest plain", () => {
    expect(markSources("Hi sbenard on feat/x of Papote, ticket PAP-1.", [
      { value: "PAP-1", kind: "input" }, { value: "feat/x", kind: "papote" }, { value: "sbenard", kind: "env" }, { value: "x", kind: "input" }, { value: "feat", kind: "input" },
    ])).toEqual([
      { text: "Hi ", kind: null }, { text: "sbenard", kind: "env" }, { text: " on ", kind: null }, { text: "feat/x", kind: "papote" },
      { text: " of Papote, ticket ", kind: null }, { text: "PAP-1", kind: "input" }, { text: ".", kind: null },
    ]);
    expect(markSources("", [])).toEqual([]);
  });

  it("gathers the marks of the inputs, the one-off env values, the facts and the Papote values", () => {
    const marks = marksOf({
      inputs: INPUTS,
      values: { ticket: " PAP-1 ", depth: "quick", urgent: true, files: "a.ts\nb.ts", notes: "" },
      oneOff: { GITHUB_USER: "me" },
      facts: { path: "src/a.rs" },
      papote: { branch: "main" },
    });
    expect(marks).toEqual(expect.arrayContaining([
      { value: "PAP-1", kind: "input" }, { value: "a.ts", kind: "input" }, { value: "me", kind: "env" },
      { value: "src/a.rs", kind: "papote" }, { value: "main", kind: "papote" },
    ]));
    expect(marks.some((m) => m.value === "true")).toBe(false);
  });

  it("says each env row", () => {
    expect(envRows(["A", "B", "C"], new Map([["A", true], ["B", false]]), { B: "x" })).toEqual([
      { name: "A", state: "set" }, { name: "B", state: "oneoff" }, { name: "C", state: "missing" },
    ]);
  });
});

function presetOf(over: Partial<PreparedPreset> = {}): PreparedPreset {
  return {
    id: "own.1", plugin: "own", place: "new-menu", places: ["new-menu"], title: "Review", prompt: "x", syntax: "jinja", inputs: INPUTS, needsDialog: true,
    needs: [], priority: 0, hidden: false, edited: false, missing: [], ...over,
  };
}

const request = (over: Partial<StartRequest> = {}): StartRequest => ({
  workspace: "dev", preset: presetOf(), place: "new-menu", facts: { workspace: "dev", plugin: "own" }, test: false, ...over,
});

const rendered = (text: string, env: { name: string; set: boolean }[] = [], papote: Record<string, string> = {}): PreparedRenderResult =>
  ({ status: "rendered", text, env, papote, inputs: [] });

interface Harness {
  form: StartForm;
  renders: PreparedRunParams[];
  starts: PreparedRunParams[];
  opened: [string, string][];
  answer: (a: (p: PreparedRunParams) => PreparedRenderResult | Error) => void;
  dispose: () => void;
}

function harness(req: StartRequest = request()): Harness {
  let answer: (p: PreparedRunParams) => PreparedRenderResult | Error = (p) => rendered(`for ${String(p.inputs?.["ticket"])}`);
  const renders: PreparedRunParams[] = [];
  const starts: PreparedRunParams[] = [];
  const opened: [string, string][] = [];
  const deps: StartDeps = {
    render: (p) => {
      renders.push(p);
      const a = answer(p);
      return a instanceof Error ? Promise.reject(a) : Promise.resolve(a);
    },
    start: (p) => { starts.push(p); return Promise.resolve("c_new"); },
    open: (c, w) => { opened.push([c, w]); },
    messageOf: (e) => (e instanceof Error ? e.message : String(e)),
  };
  let form!: StartForm;
  const dispose = createRoot((d) => { form = createStartForm(() => req, deps); return d; });
  return { form, renders, starts, opened, answer: (a) => { answer = a; }, dispose };
}

describe("the Start dialog's form", () => {
  let h: Harness | undefined;
  beforeEach(() => { vi.useFakeTimers(); });
  afterEach(() => { h?.dispose(); h = undefined; vi.useRealTimers(); });

  it("renders at once with the defaults, then Start is on and sends what was rendered", async () => {
    h = harness();
    expect(h.form.pending()).toBe(true);
    expect(h.form.canStart()).toBe(false);
    await vi.advanceTimersByTimeAsync(0);
    expect(h.renders).toHaveLength(1);
    expect(h.renders[0]).toMatchObject({ workspace: "dev", preset: "own.1", place: "new-menu", inputs: { ticket: "PAP-1", urgent: true, files: ["a.ts", "b.ts"] } });
    expect(h.form.segments()?.map((s) => s.text).join("")).toBe("for PAP-1");
    expect(h.form.segments()?.find((s) => s.kind === "input")?.text).toBe("PAP-1");
    expect(h.form.canStart()).toBe(true);
    expect(await h.form.start()).toBe(true);
    expect(h.starts).toEqual([h.renders[0]]);
    expect(h.opened).toEqual([["c_new", "dev"]]);
  });

  it("waits for a pause after a change, asks once for several, and drops an answer that is out of date", async () => {
    h = harness();
    await vi.advanceTimersByTimeAsync(0);
    h.form.setValue("ticket", "A");
    h.form.setValue("ticket", "AB");
    expect(h.form.pending()).toBe(true);
    await vi.advanceTimersByTimeAsync(PREVIEW_DELAY_MS - 1);
    expect(h.renders).toHaveLength(1);
    await vi.advanceTimersByTimeAsync(1);
    expect(h.renders).toHaveLength(2);
    expect(h.renders[1]?.inputs?.["ticket"]).toBe("AB");
    expect(h.form.pending()).toBe(false);
    expect(h.form.segments()?.map((s) => s.text).join("")).toBe("for AB");
  });

  it("renders nothing while a required input is empty, and keeps Start off", async () => {
    h = harness();
    await vi.advanceTimersByTimeAsync(0);
    h.form.setValue("ticket", "");
    await vi.advanceTimersByTimeAsync(PREVIEW_DELAY_MS);
    expect(h.form.empty()).toEqual(["ticket"]);
    expect(h.form.result()).toBeNull();
    expect(h.form.pending()).toBe(false);
    expect(h.form.canStart()).toBe(false);
    expect(h.renders).toHaveLength(1);
  });

  it("keeps Start off with the template's error and its line", async () => {
    h = harness();
    h.answer(() => ({ status: "failed", line: 2, message: "unexpected end of template" }));
    await vi.advanceTimersByTimeAsync(0);
    expect(h.form.result()).toEqual({ status: "failed", line: 2, message: "unexpected end of template" });
    expect(h.form.segments()).toBeNull();
    expect(h.form.canStart()).toBe(false);
    expect(await h.form.start()).toBe(false);
    expect(h.starts).toEqual([]);
  });

  it("shows the missing env variable, takes a value for this start only, and then renders", async () => {
    h = harness();
    h.answer((p) => (p.env?.["GITHUB_USER"] === undefined
      ? { status: "failed", message: "not set", missingEnv: ["GITHUB_USER", "GITHUB_ORG"], env: [{ name: "GITHUB_USER", set: false }, { name: "GITHUB_ORG", set: false }, { name: "HOME", set: true }] }
      : rendered("Hi me", [{ name: "GITHUB_USER", set: false }])));
    await vi.advanceTimersByTimeAsync(0);
    expect(h.form.env()).toEqual([
      { name: "GITHUB_USER", state: "missing" }, { name: "GITHUB_ORG", state: "missing" }, { name: "HOME", state: "set" },
    ]);
    h.form.setOneOff("GITHUB_ORG", "co");
    await vi.advanceTimersByTimeAsync(PREVIEW_DELAY_MS);
    expect(h.form.env().filter((r) => r.state === "missing")).toEqual([{ name: "GITHUB_USER", state: "missing" }]);
    h.form.setOneOff("GITHUB_ORG", "");
    expect(h.form.env().filter((r) => r.state === "missing")).toHaveLength(2);
    expect(h.form.canStart()).toBe(false);
    h.form.setOneOff("GITHUB_USER", "me");
    await vi.advanceTimersByTimeAsync(PREVIEW_DELAY_MS);
    expect(h.renders.at(-1)?.env).toEqual({ GITHUB_USER: "me" });
    expect(h.form.env()).toEqual([{ name: "GITHUB_USER", state: "oneoff" }]);
    expect(h.form.sent()).toEqual(["GITHUB_USER"]);
    expect(h.form.segments()?.find((s) => s.kind === "env")?.text).toBe("me");
    expect(h.form.canStart()).toBe(true);
  });

  it("lists the env names that go to the model, and marks the Papote values the core named", async () => {
    h = harness();
    h.answer(() => rendered("Hi sbenard on main", [{ name: "GITHUB_USER", set: true }], { branch: "main" }));
    await vi.advanceTimersByTimeAsync(0);
    expect(h.form.sent()).toEqual(["GITHUB_USER"]);
    expect(h.form.env()).toEqual([{ name: "GITHUB_USER", state: "set" }]);
    expect(h.form.segments()?.find((s) => s.kind === "papote")?.text).toBe("main");
  });

  it("says a refusal of the socket, never starts a test, and keeps the dialog on a failed start", async () => {
    h = harness();
    h.answer(() => new Error("offline"));
    await vi.advanceTimersByTimeAsync(0);
    expect(h.form.error()).toBe("offline");
    expect(h.form.canStart()).toBe(false);
    h.dispose();
    h = harness(request({ test: true }));
    await vi.advanceTimersByTimeAsync(0);
    expect(h.form.canStart()).toBe(false);
    expect(await h.form.start()).toBe(false);
    expect(h.starts).toEqual([]);
  });

  it("says a start the socket refused, and leaves the form as it was", async () => {
    const deps: StartDeps = {
      render: () => Promise.resolve(rendered("ok")),
      start: () => Promise.reject(new Error("no place for it")),
      open: () => undefined,
      messageOf: (e) => (e instanceof Error ? e.message : String(e)),
    };
    let form!: StartForm;
    const dispose = createRoot((d) => { form = createStartForm(() => request({ preset: presetOf({ inputs: [] }) }), deps); return d; });
    try {
      await vi.advanceTimersByTimeAsync(0);
      expect(form.canStart()).toBe(true);
      expect(await form.start()).toBe(false);
      expect(form.error()).toBe("no place for it");
      expect(form.starting()).toBe(false);
    } finally {
      dispose();
    }
  });
});

describe("paramsOf", () => {
  it("carries the file, the selection and only the env values given", () => {
    const params = paramsOf(request({ file: "a.rs", selection: "x" }), { ticket: "T" }, { A: "1", B: "" });
    expect(params).toMatchObject({ file: "a.rs", selection: "x", env: { A: "1" } });
    expect(paramsOf(request(), {}, { B: "" }).env).toBeUndefined();
  });

  it("names the draft, not the preset, in draft mode", () => {
    const draft = { prompt: "x", inputs: INPUTS, places: ["new-menu"] };
    const params = paramsOf(request({ draft, test: true }), {}, {});
    expect(params.draft).toEqual(draft);
    expect(params.preset).toBeUndefined();
  });
});

describe("the form in draft mode", () => {
  beforeEach(() => { vi.useFakeTimers(); });
  afterEach(() => { vi.useRealTimers(); });

  it("renders the draft and never starts, even when it is not marked a test", async () => {
    const draft = { prompt: "x", places: ["new-menu"] };
    const h = harness(request({ draft }));
    try {
      await vi.advanceTimersByTimeAsync(0);
      expect(h.renders[0]?.draft).toEqual(draft);
      expect(h.form.canStart()).toBe(false);
      expect(await h.form.start()).toBe(false);
      expect(h.starts).toEqual([]);
    } finally {
      h.dispose();
    }
  });
});

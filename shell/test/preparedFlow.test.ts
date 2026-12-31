import type { ChoicePatch } from "@bindings/ChoicePatch";
import type { ProviderOption } from "@bindings/ProviderOption";
import { describe, expect, it } from "vitest";
import type { PreparedRenderResult, PreparedRunParams } from "../src/api/preparedWire";
import { RpcFailure, codes } from "../src/api/rpc";
import { MAX_FACT_CHARS, MAX_PROMPT_CHARS } from "../src/state/prepared";
import {
  fitSetup,
  preparedHref,
  runPrepared,
  type PreparedDeps,
  type SetupOptions,
  type SetupReplacement,
} from "../src/state/preparedFlow";

function provider(id: string, models: string[]): ProviderOption {
  return {
    id,
    label: id,
    kind: "api",
    reason: null,
    defaultModel: models[0] ?? "",
    models: models.map((m) => ({ id: m, label: m, takesEffort: true, takesImages: false, defaultEffort: null })),
  };
}

const OPTIONS: SetupOptions = {
  agents: [{ name: "assistant", label: "Assistant" }, { name: "reviewer", label: "Reviewer" }],
  providers: [provider("anthropic", ["opus", "sonnet"]), provider("demo", ["echo"])],
};

describe("fitSetup", () => {
  it("keeps what the workspace offers", () => {
    const choice: ChoicePatch = { agent: "reviewer", provider: "demo", model: "echo", effort: "medium" };
    expect(fitSetup(choice, OPTIONS)).toEqual({ choice, replaced: [] });
  });

  it("drops an unknown agent, provider and model and lists them", () => {
    expect(fitSetup({ agent: "wiki.writer", provider: "openai", model: "gpt", effort: null }, OPTIONS)).toEqual({
      choice: { effort: null },
      replaced: [
        { field: "agent", value: "wiki.writer" },
        { field: "provider", value: "openai" },
        { field: "model", value: "gpt" },
      ],
    });
  });

  it("checks a model against the named provider's models", () => {
    expect(fitSetup({ provider: "demo", model: "opus" }, OPTIONS).replaced).toEqual([{ field: "model", value: "opus" }]);
    expect(fitSetup({ model: "opus" }, OPTIONS).choice).toEqual({ model: "opus" });
  });

  it("leaves out approvalMode silently, and checks nothing it does not know", () => {
    expect(fitSetup({ approvalMode: "never" }, OPTIONS)).toEqual({ choice: {}, replaced: [] });
    expect(fitSetup({ agent: "x", model: "y" }, { agents: undefined, providers: undefined }))
      .toEqual({ choice: { agent: "x", model: "y" }, replaced: [] });
    expect(fitSetup(undefined, OPTIONS)).toEqual({ choice: {}, replaced: [] });
  });
});

interface Calls {
  renders: PreparedRunParams[];
  creates: { workspace: string; choice: ChoicePatch; preset: string | undefined }[];
  drafts: [string, string][];
  notes: [string, readonly SetupReplacement[]][];
  opened: [string, string][];
  log: string[];
}

const rendered = (text: string): PreparedRenderResult => ({ status: "rendered", text, env: [], papote: {}, inputs: [], parts: [{ text }], at: "2026-12-31T10:00:00Z", missingInputs: [] });

function fakeDeps(answers: (string | Error)[], render: PreparedRenderResult | Error = rendered("Explain src/a.rs")): { deps: PreparedDeps; calls: Calls } {
  const calls: Calls = { renders: [], creates: [], drafts: [], notes: [], opened: [], log: [] };
  const deps: PreparedDeps = {
    options: () => Promise.resolve(OPTIONS),
    render: (params) => {
      calls.renders.push(params);
      calls.log.push("render");
      return render instanceof Error ? Promise.reject(render) : Promise.resolve(render);
    },
    create: (workspace, choice, preset) => {
      calls.creates.push({ workspace, choice, preset });
      calls.log.push("create");
      const next = answers.shift();
      return next instanceof Error || next === undefined ? Promise.reject(next ?? new Error("no answer")) : Promise.resolve(next);
    },
    setDraft: (c, t) => { calls.drafts.push([c, t]); calls.log.push("draft"); },
    setNote: (c, r) => { calls.notes.push([c, r]); calls.log.push("note"); },
    open: (c, w) => { calls.opened.push([c, w]); calls.log.push("open"); },
  };
  return { deps, calls };
}

const REQUEST = { workspace: "dev", place: "files.tree-row", context: { path: "src/a.rs", lines: "3-4", n: 3, gone: null } };

describe("runPrepared", () => {
  it("renders, creates from the preset, prefills, then opens, and never sends", async () => {
    const { deps, calls } = fakeDeps(["c_1"]);
    const out = await runPrepared({ id: "files.explain", plugin: "files", title: "Explain", choice: { effort: "high" } }, REQUEST, deps);
    expect(out).toEqual({ ok: true, conversation: "c_1", replaced: [], cut: false });
    // The facts as text; an absent one left out; `workspace` and `plugin` are the core's to add.
    expect(calls.renders).toEqual([{ workspace: "dev", preset: "files.explain", place: "files.tree-row", facts: { path: "src/a.rs", lines: "3-4", n: "3" } }]);
    expect(calls.creates).toEqual([{ workspace: "dev", choice: { effort: "high" }, preset: "files.explain" }]);
    expect(calls.drafts).toEqual([["c_1", "Explain src/a.rs"]]);
    expect(calls.notes).toEqual([]);
    expect(calls.log).toEqual(["render", "create", "draft", "open"]);
  });

  it("sends the selection as its picker cut it, the open file, and the facts cut to their limits", async () => {
    const { deps, calls } = fakeDeps(["c_1"]);
    await runPrepared({ id: "own.1", plugin: "own" }, { ...REQUEST, context: { big: "b".repeat(MAX_FACT_CHARS + 1) }, selection: "picked", file: "src/a.rs" }, deps);
    const sent = calls.renders[0];
    expect(sent?.selection).toBe("picked");
    expect(sent?.file).toBe("src/a.rs");
    expect(sent?.facts?.big).toBe(`${"b".repeat(MAX_FACT_CHARS)}…`);
  });

  it("cuts the rendered prompt at its limit", async () => {
    const { deps, calls } = fakeDeps(["c_1"], rendered("p".repeat(MAX_PROMPT_CHARS + 50)));
    const out = await runPrepared({ id: "own.1", plugin: "own" }, REQUEST, deps);
    expect(out.ok && out.cut).toBe(true);
    const draft = calls.drafts[0]?.[1] ?? "";
    expect(Array.from(draft).length).toBeLessThanOrEqual(MAX_PROMPT_CHARS);
    expect(draft.endsWith("more characters)")).toBe(true);
  });

  it("drops what the workspace lacks and notes it", async () => {
    const { deps, calls } = fakeDeps(["c_2"]);
    await runPrepared({ id: "wiki.update", plugin: "wiki", choice: { agent: "wiki.writer", effort: "low" } }, REQUEST, deps);
    expect(calls.creates[0]?.choice).toEqual({ effort: "low" });
    expect(calls.notes).toEqual([["c_2", [{ field: "agent", value: "wiki.writer" }]]]);
  });

  it("stops before create when the render fails, naming the preset and the line", async () => {
    const failed: PreparedRenderResult = { status: "failed", line: 2, message: "fact.selection is undefined", missingEnv: [], missingInputs: [], parts: [] };
    const { deps, calls } = fakeDeps(["c_3"], failed);
    const out = await runPrepared({ id: "files.b", plugin: "files", title: "Explain" }, REQUEST, deps);
    expect(out).toEqual({ ok: false, message: "Explain could not be written (line 2 of its template): fact.selection is undefined" });
    expect(calls.log).toEqual(["render"]);
    const again = fakeDeps([], { ...failed, line: undefined });
    expect(await runPrepared({ id: "files.b", plugin: "files" }, REQUEST, again.deps)).toEqual({ ok: false, message: "files.b could not be written: fact.selection is undefined" });
  });

  it("throws a failed render request, creating nothing", async () => {
    const { deps, calls } = fakeDeps(["c_3"], new RpcFailure({ code: codes.disconnected, message: "closed" }));
    await expect(runPrepared({ id: "own.1", plugin: "own" }, REQUEST, deps)).rejects.toThrow("closed");
    expect(calls.log).toEqual(["render"]);
  });

  it("starts no stored preset with an empty composer and renders nothing", async () => {
    const { deps, calls } = fakeDeps(["c_5"]);
    await runPrepared({ plugin: "papote", choice: { agent: "assistant" } }, { workspace: "dev", context: {} }, deps);
    expect(calls.log).toEqual(["create", "draft", "open"]);
    expect(calls.creates[0]?.preset).toBeUndefined();
    expect(calls.drafts).toEqual([["c_5", ""]]);
  });

  it("retries once with an empty setup on -32602, noting every named field", async () => {
    const refused = new RpcFailure({ code: codes.invalidParams, message: "unknown agent" });
    const { deps, calls } = fakeDeps([refused, "c_4"]);
    const out = await runPrepared({ id: "own.1", plugin: "own", choice: { agent: "reviewer", model: "opus" } }, REQUEST, deps);
    expect(out.ok && out.conversation).toBe("c_4");
    expect(calls.creates.map((c) => [c.choice, c.preset])).toEqual([[{ agent: "reviewer", model: "opus" }, "own.1"], [{}, "own.1"]]);
    expect(calls.notes[0]?.[1]).toEqual([{ field: "agent", value: "reviewer" }, { field: "model", value: "opus" }]);
  });

  it("throws another failure of create, with no draft and no navigation", async () => {
    const { deps, calls } = fakeDeps([new RpcFailure({ code: codes.disconnected, message: "closed" })]);
    await expect(runPrepared({ id: "own.1", plugin: "own" }, REQUEST, deps)).rejects.toThrow("closed");
    expect(calls.log).toEqual(["render", "create"]);
  });
});

describe("preparedHref", () => {
  const here = (c: string) => `/w/dev/files/src/a.rs?c=${c}`;

  it("opens in place on the workspace's own pages, Home and the conversations view", () => {
    expect(preparedHref({ name: "workspace", slug: "dev", tab: "files", path: ["src", "a.rs"] }, "c_1", "dev", here)).toBe(here("c_1"));
    expect(preparedHref({ name: "home" }, "c_1", "dev", here)).toBe(here("c_1"));
    expect(preparedHref({ name: "conversations" }, "c_1", "dev", here)).toBe(here("c_1"));
    // A Settings page framed on the workspace (`?ws=dev`) holds its panel: in place too.
    expect(preparedHref({ name: "settings", category: "plugins", page: "marketplace", plugin: "git" }, "c_1", "dev", here, "dev")).toBe(here("c_1"));
    expect(preparedHref({ name: "settings", category: "plugins", page: "marketplace", plugin: "git" }, "c_1", "dev", here, "other")).toBe("/w/dev?c=c_1");
  });

  it("leads to the workspace's address from another workspace", () => {
    expect(preparedHref({ name: "workspace", slug: "other", tab: null, path: [] }, "c_1", "dev", here)).toBe("/w/dev?c=c_1");
  });
});

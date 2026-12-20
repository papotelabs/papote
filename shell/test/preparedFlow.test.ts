import type { ChoicePatch } from "@bindings/ChoicePatch";
import type { ProviderOption } from "@bindings/ProviderOption";
import { describe, expect, it } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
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
  creates: { workspace: string; choice: ChoicePatch }[];
  drafts: [string, string][];
  notes: [string, readonly SetupReplacement[]][];
  opened: [string, string][];
  log: string[];
}

function fakeDeps(answers: (string | Error)[]): { deps: PreparedDeps; calls: Calls } {
  const calls: Calls = { creates: [], drafts: [], notes: [], opened: [], log: [] };
  const deps: PreparedDeps = {
    options: () => Promise.resolve(OPTIONS),
    create: (workspace, choice) => {
      calls.creates.push({ workspace, choice });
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

const REQUEST = { workspace: "dev", context: { path: "src/a.rs", lines: "3-4" } };

describe("runPrepared", () => {
  it("creates, prefills, then opens, and never sends", async () => {
    const { deps, calls } = fakeDeps(["c_1"]);
    const out = await runPrepared({ plugin: "files", prompt: "Explain {path} ({lines}) in {workspace} for {plugin}", choice: { effort: "high" } }, REQUEST, deps);
    expect(out).toEqual({ ok: true, conversation: "c_1", replaced: [], cut: false });
    expect(calls.creates).toEqual([{ workspace: "dev", choice: { effort: "high" } }]);
    expect(calls.drafts).toEqual([["c_1", "Explain src/a.rs (3-4) in dev for files"]]);
    expect(calls.notes).toEqual([]);
    expect(calls.log).toEqual(["create", "draft", "open"]);
  });

  it("drops what the workspace lacks and notes it", async () => {
    const { deps, calls } = fakeDeps(["c_2"]);
    await runPrepared({ plugin: "wiki", prompt: "Update", choice: { agent: "wiki.writer", effort: "low" } }, REQUEST, deps);
    expect(calls.creates[0]?.choice).toEqual({ effort: "low" });
    expect(calls.notes).toEqual([["c_2", [{ field: "agent", value: "wiki.writer" }]]]);
  });

  it("stops before create when a fact is missing", async () => {
    const { deps, calls } = fakeDeps(["c_3"]);
    const out = await runPrepared({ plugin: "files", prompt: "{selection}" }, REQUEST, deps);
    expect(out.ok).toBe(false);
    if (!out.ok) expect(out.message).toContain("selection");
    expect(calls.log).toEqual([]);
  });

  it("retries once with an empty setup on -32602, noting every named field", async () => {
    const refused = new RpcFailure({ code: codes.invalidParams, message: "unknown agent" });
    const { deps, calls } = fakeDeps([refused, "c_4"]);
    const out = await runPrepared({ plugin: "own", prompt: "Hi", choice: { agent: "reviewer", model: "opus" } }, REQUEST, deps);
    expect(out.ok && out.conversation).toBe("c_4");
    expect(calls.creates.map((c) => c.choice)).toEqual([{ agent: "reviewer", model: "opus" }, {}]);
    expect(calls.notes[0]?.[1]).toEqual([{ field: "agent", value: "reviewer" }, { field: "model", value: "opus" }]);
  });

  it("throws another failure of create, with no draft and no navigation", async () => {
    const { deps, calls } = fakeDeps([new RpcFailure({ code: codes.disconnected, message: "closed" })]);
    await expect(runPrepared({ plugin: "own", prompt: "Hi" }, REQUEST, deps)).rejects.toThrow("closed");
    expect(calls.log).toEqual(["create"]);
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

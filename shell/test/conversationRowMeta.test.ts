import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import { describe, expect, it } from "vitest";
import { rowMeta, type RowMetaSource } from "../src/state/conversationRowMeta";
import { chipTitle, shownModel } from "../src/state/pame";

const options: ChoiceOptions = {
  agents: [{ name: "assistant", label: "Assistant" }, { name: "rust.writer", label: "Rust writer" }],
  providers: [
    {
      id: "claude-code", label: "Claude Code", kind: "outside-agent", reason: null, defaultModel: "default",
      models: [
        { id: "default", label: "Default", takesEffort: true, takesImages: true, defaultEffort: "high" },
        { id: "claude-opus-5-5", label: "Opus 5.5", takesEffort: true, takesImages: true, defaultEffort: "high" },
      ],
    },
    {
      id: "demo", label: "Demo", kind: "demo", reason: null, defaultModel: "demo",
      models: [{ id: "demo", label: "Demo", takesEffort: false, takesImages: false, defaultEffort: null }],
    },
    {
      id: "acme", label: "Acme", kind: "api", reason: null, defaultModel: "quiet",
      models: [{ id: "quiet", label: "Quiet", takesEffort: true, takesImages: false, defaultEffort: null }],
    },
  ],
};
const levels: Record<string, string> = { "important-only": "Only most important", never: "Never ask" };
const levelName = (id: string): string => levels[id] ?? id;

const row = (over: Partial<RowMetaSource> = {}): RowMetaSource => ({
  agent: "assistant", provider: "claude-code", model: "claude-opus-5-5", effort: "high", approvalMode: "important-only", ...over,
});

describe("shownModel", () => {
  it("names the plan's model by the one that ran, never \"Default\"", () => {
    const session = { provider: "claude-code", model: "claude-opus-5-5" };
    expect(shownModel(options, { provider: "claude-code", model: "default", outsideSession: session })).toBe("Opus 5.5");
    expect(shownModel(options, { provider: "claude-code", model: "default", outsideSession: { ...session, model: "claude-new-6" } })).toBe("claude-new-6");
  });
  it("says the plan picks it before any run, or after a run on another provider", () => {
    expect(shownModel(options, { provider: "claude-code", model: "default" })).toBe("Claude Code's plan model");
    expect(shownModel(options, { provider: "claude-code", model: "default", outsideSession: { provider: "other", model: "x" } })).toBe("Claude Code's plan model");
    expect(shownModel(options, { provider: "claude-code", model: "default", outsideSession: { provider: "claude-code", model: null } })).toBe("Claude Code's plan model");
  });
  it("names any other model by its label", () => {
    expect(shownModel(options, { provider: "claude-code", model: "claude-opus-5-5" })).toBe("Opus 5.5");
    expect(shownModel(null, { provider: "claude-code", model: "claude-opus-5-5" })).toBe("claude-opus-5-5");
  });
  it("feeds the chip's title", () => {
    expect(chipTitle(options, { agent: "assistant", provider: "claude-code", model: "default", effort: "low" })).toBe("Assistant · Claude Code Claude Code's plan model · Low");
    expect(chipTitle(options, { agent: "assistant", provider: "claude-code", model: "default", effort: null })).toBe("Assistant · Claude Code Claude Code's plan model · High");
  });
});

describe("rowMeta", () => {
  it("joins agent, model, effort and approval level", () => {
    expect(rowMeta(row(), options, levelName)).toBe("Assistant · Opus 5.5 · High · Only most important");
  });
  it("names the agent among the workspace's agents when given, else by the core's rule", () => {
    const own = row({ agent: "typescript.debugger" });
    expect(rowMeta(own, options, levelName, [{ name: "typescript.debugger", label: "TypeScript debugger" }])).toMatch(/^TypeScript debugger · /);
    expect(rowMeta(own, options, levelName)).toMatch(/^Typescript debugger · /);
  });
  it("adds a working folder by its label, else its path", () => {
    const folder = { plugin: "git", path: ".papote/work/fix-row", label: "papote/fix-row" };
    expect(rowMeta(row({ workingFolder: folder }), options, levelName)).toBe("Assistant · Opus 5.5 · High · Only most important · papote/fix-row");
    expect(rowMeta(row({ workingFolder: { ...folder, label: " " } }), options, levelName)).toMatch(/· \.papote\/work\/fix-row$/);
  });
  it("shows an effort not set as the level the model then runs at, and never writes \"default\"", () => {
    const plan = row({ agent: "rust.writer", model: "default", effort: null, approvalMode: "never" });
    expect(rowMeta(plan, options, levelName)).toBe("Rust writer · Claude Code's plan model · High · Never ask");
    expect(rowMeta(row({ effort: null }), options, levelName)).toBe("Assistant · Opus 5.5 · High · Only most important");
    expect(rowMeta(plan, options, levelName)).not.toMatch(/\bdefault\b/i);
  });
  it("leaves out an effort not taken, or not set with no level known", () => {
    const demo = row({ provider: "demo", model: "demo", effort: "max" });
    expect(rowMeta(demo, options, levelName)).toBe("Assistant · Demo · Only most important");
    const quiet = row({ provider: "acme", model: "quiet", effort: null });
    expect(rowMeta(quiet, options, levelName)).toBe("Assistant · Quiet · Only most important");
    expect(rowMeta(row({ effort: null }), null, levelName)).toBe("Assistant · claude-opus-5-5 · Only most important");
  });
  it("names a level of the person's own as levels.ts does", () => {
    expect(rowMeta(row({ approvalMode: "careful" }), options, levelName)).toMatch(/· careful$/);
  });
});

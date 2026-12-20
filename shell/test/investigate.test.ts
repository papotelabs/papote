// @vitest-environment jsdom
// The first message Investigate sends: the error, its context, the tool's arguments, cut sensibly.
// (jsdom: state/investigate.ts imports the router, which reads the page's address on load.)

import { describe, expect, it } from "vitest";
import { ARGS_MAX, ARG_VALUE_MAX, AREA_DETAIL, areaContext, argsText, buildInvestigateMessage, isoOf, pluginOfTool, type ErrorContext } from "../src/state/investigate";

describe("areaContext", () => {
  it("says the surface, the page or section, the plugin and the error in the message", () => {
    const ctx = areaContext("settings", "Plugin settings: save", "The file is read-only.", {
      plugin: "git",
      details: { Setting: "remote" },
      at: new Date("2026-12-17T10:20:30.000Z"),
    });
    expect(ctx).toEqual({
      surface: "settings",
      message: "The file is read-only.",
      plugin: "git",
      details: { [AREA_DETAIL]: "Plugin settings: save", Setting: "remote" },
      at: new Date("2026-12-17T10:20:30.000Z"),
    });
    const message = buildInvestigateMessage(ctx);
    expect(message).toContain("a settings page");
    expect(message).toContain(`- ${AREA_DETAIL}: Plugin settings: save`);
    expect(message).toContain("`git`");
  });

  it("leaves the plugin out when there is none or it is empty", () => {
    expect(areaContext("install", "Marketplace", "boom").plugin).toBeUndefined();
    expect(areaContext("install", "Marketplace", "boom", { plugin: "" })).not.toHaveProperty("plugin");
  });
});

const AT = "2026-12-17T10:20:30.000Z";

describe("buildInvestigateMessage", () => {
  it("holds the error and every fact given", () => {
    const ctx: ErrorContext = {
      surface: "tool-call",
      message: "file not found: src/a.ts",
      conversation: { id: "c-1", title: "Fix the build" },
      plugin: "files",
      tool: { name: "files.read", args: { path: "src/a.ts" } },
      code: "not-found",
      details: { "Card kind": "turn-failed" },
      at: new Date(AT),
    };
    const text = buildInvestigateMessage(ctx);
    expect(text).toContain("## Error\n\n```text\nfile not found: src/a.ts\n```");
    expect(text).toContain("- Where it showed: a failed tool call line in the conversation");
    expect(text).toContain("- Conversation: c-1 (Fix the build)");
    expect(text).toContain("- Plugin: `files`");
    expect(text).toContain("- Tool: `files.read`");
    expect(text).toContain("- Code: `not-found`");
    expect(text).toContain(`- When: ${AT}`);
    expect(text).toContain("- Card kind: turn-failed");
    expect(text).toContain("## Arguments of `files.read`");
  });

  it("leaves out what is missing", () => {
    const text = buildInvestigateMessage({ surface: "toast", message: "Boom", at: AT });
    expect(text).toContain("- Where it showed: a toast");
    expect(text).toContain(`- When: ${AT}`);
    for (const absent of ["Conversation:", "Plugin:", "Tool:", "Code:", "## Arguments"]) expect(text).not.toContain(absent);
  });

  it("names a conversation by its id alone when it has no title", () => {
    expect(buildInvestigateMessage({ surface: "bell", message: "x", conversation: { id: "c-9" }, at: AT })).toContain("- Conversation: c-9\n");
  });

  it("writes the arguments as indented JSON", () => {
    const text = buildInvestigateMessage({ surface: "tool-call", message: "x", tool: { name: "git.log", args: { limit: 3, path: "a" } }, at: AT });
    expect(text).toContain('```json\n{\n  "limit": 3,\n  "path": "a"\n}\n```');
  });

  it("cuts a long string inside the arguments, and the arguments whole", () => {
    const long = "a".repeat(ARG_VALUE_MAX + 100);
    const one = argsText({ content: long });
    expect(one.json).toBe(true);
    expect(one.text).toContain("(100 more characters cut)");
    expect(one.text).not.toContain(long);
    const many = argsText(Array.from({ length: 200 }, (_, i) => ({ i, text: "b".repeat(100) })));
    expect(many.text.length).toBeLessThan(ARGS_MAX + 60);
    expect(many.text).toMatch(/more characters cut\)$/);
  });

  it("keeps a fence no backtick in the error can close", () => {
    const text = buildInvestigateMessage({ surface: "toast", message: "see ```code```", at: AT });
    expect(text).toContain("````text\nsee ```code```\n````");
  });

  it("writes a string argument as text", () => {
    expect(argsText("plain")).toEqual({ text: "plain", json: false });
  });
});

describe("isoOf", () => {
  it("reads a date, milliseconds and an ISO string", () => {
    expect(isoOf(new Date(AT))).toBe(AT);
    expect(isoOf(Date.parse(AT))).toBe(AT);
    expect(isoOf(AT)).toBe(AT);
  });
  it("keeps what does not read as a time", () => { expect(isoOf("soon")).toBe("soon"); });
});

describe("pluginOfTool", () => {
  it("is the part before the first dot", () => { expect(pluginOfTool("git.status")).toBe("git"); });
  it("is none for an undotted name", () => { expect(pluginOfTool("Bash")).toBeUndefined(); });
});

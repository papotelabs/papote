// Settings › Agents' pure part (state/agentEntries.ts): the list grouped by origin, and how a
// file's model, tools and warnings are named.

import type { AgentEntry } from "@bindings/AgentEntry";
import { describe, expect, it } from "vitest";
import { agentDisplayName, fileAction, fileLink, groupAgents, ignoredCount, modelText, opensInFiles, overridePathOf, sharedWarnings, tierWarning, toolsText } from "../src/state/agentEntries";
import { atCount } from "../src/state/agentStrings";

const entry = (name: string, origin: AgentEntry["origin"], extra: Partial<AgentEntry> = {}): AgentEntry => ({
  name, description: "", origin, disallowedTools: [], ignored: [], unmappedTools: [], ...extra,
});

const assistant = entry("assistant", { kind: "papote" });
const reviewer = entry("reviewer", { kind: "workspace" }, { path: ".papote/agents/reviewer.md" });
const notes = entry("release-notes", { kind: "workspace" }, { path: ".papote/agents/release-notes.md" });
const git = entry("git.engineer", { kind: "plugin", plugin: "git" }, { path: "agents/engineer.md" });
const wiki = entry("wiki.writer", { kind: "plugin", plugin: "wiki" }, { path: "agents/writer.md" });

describe("groupAgents", () => {
  it("groups by origin, one group per plugin, in the order the server lists them", () => {
    const groups = groupAgents([assistant, reviewer, notes, git, wiki]);
    expect(groups.map((g) => g.key)).toEqual(["papote", "workspace", "plugin:git", "plugin:wiki"]);
    expect(groups.map((g) => g.plugin)).toEqual([null, null, "git", "wiki"]);
    expect(groups[1]?.agents.map((a) => a.name)).toEqual(["reviewer", "release-notes"]);
  });

  it("keeps a plugin's agents together even when listed apart, and answers nothing for no agent", () => {
    const later = entry("git.reviewer", { kind: "plugin", plugin: "git" });
    expect(groupAgents([git, wiki, later]).map((g) => g.agents.length)).toEqual([2, 1]);
    expect(groupAgents([])).toEqual([]);
  });
});

describe("names and warnings to read", () => {
  it("names a plugin's agent that has no label by its own part, and leaves every other label alone", () => {
    expect(agentDisplayName(wiki, "wiki.writer")).toBe("Writer");
    expect(agentDisplayName(entry("git.release-notes", { kind: "plugin", plugin: "git" }), "git.release-notes")).toBe("Release notes");
    expect(agentDisplayName(wiki, "Wiki writer")).toBe("Wiki writer");
    expect(agentDisplayName(notes, "release-notes")).toBe("release-notes");
  });

  it("says a tier that is not the one asked for, and which warnings two rows or more share", () => {
    const none = tierWarning(null, { asked: "best", provider: "demo", used: null });
    expect(none).toBe("no tier mapped on Demo: the file's model is skipped");
    expect(tierWarning(null, { asked: "fast", provider: "demo", used: "balanced" })).toMatch(/^fast isn't mapped on Demo: uses balanced$/i);
    expect(tierWarning(null, { asked: "fast", provider: "demo", used: "fast" })).toBeNull();
    expect(tierWarning(null, undefined)).toBeNull();
    expect(sharedWarnings([none, "alone", null, none])).toEqual([{ text: none, count: 2 }]);
  });
});

describe("modelText", () => {
  it("names a tier, an exact model, or says it inherits", () => {
    expect(modelText(undefined)).toBe("inherits");
    expect(modelText({ kind: "tier", tier: "fast" })).toBe("fast");
    expect(modelText({ kind: "tier", tier: "best" })).toBe("best");
    expect(modelText({ kind: "exact", provider: "anthropic", model: "claude-opus-4-6" })).toBe("anthropic/claude-opus-4-6");
  });
});

describe("toolsText", () => {
  it("says every tool when the file has no allowlist", () => {
    expect(toolsText({ disallowedTools: [] }, "Dev")).toBe("every tool in Dev");
    expect(toolsText({ disallowedTools: ["git.push"] }, "Dev")).toBe("every tool in Dev · not git.push");
  });

  it("lists the allowlist, then what is denied", () => {
    expect(toolsText({ tools: ["files.read", "git.diff"], disallowedTools: [] }, "Dev")).toMatch(/^files\.read.*git\.diff$/);
    expect(toolsText({ tools: ["git.log"], disallowedTools: ["git.push"] }, "Dev")).toBe("git.log · not git.push");
  });

  it("says an empty allowlist leaves only the tools that are always there", () => {
    expect(toolsText({ tools: [], disallowedTools: [] }, "Dev")).toBe("none but ask, confirm and notify");
  });
});

describe("warnings", () => {
  it("counts the unknown keys, the tools without an equivalent, a bare model and the bad values together", () => {
    const copied = entry("reviewer", { kind: "workspace" }, { ignored: ["permissionMode"], unmappedTools: ["NotebookEdit"] });
    expect(ignoredCount(copied)).toBe(2);
    expect(ignoredCount({ ...copied, ignoredModel: "claude-opus-4-6" })).toBe(3);
    expect(ignoredCount({ ...copied, ignoredValues: [{ field: "icon", message: "bad" }, { field: "color", message: "bad" }] })).toBe(4);
    expect(ignoredCount(reviewer)).toBe(0);
    expect(atCount("warn.title", 1)).toBe("1 thing in its file was ignored");
    expect(atCount("warn.title", 2)).toBe("2 things in its file were ignored");
  });
});

describe("Show me", () => {
  it("opens a workspace agent's file, not Papote's own nor a plugin's", () => {
    expect(opensInFiles(reviewer)).toBe(true);
    expect(opensInFiles(assistant)).toBe(false);
    expect(opensInFiles(git)).toBe(false);
    expect(opensInFiles(entry("broken", { kind: "workspace" }))).toBe(false);
  });

  it("customizes Papote's own and a plugin's, then opens their override", () => {
    expect(fileAction(reviewer)).toBe("open");
    expect(fileAction(assistant)).toBe("customize");
    expect(fileAction(git)).toBe("customize");
    expect(fileAction({ ...git, overridePath: overridePathOf("git.engineer") })).toBe("override");
    expect(fileAction({ ...git, problem: { message: "bad" } })).toBeNull();
    expect(fileAction(entry("broken", { kind: "workspace" }))).toBeNull();
    expect(overridePathOf("assistant")).toBe(".papote/agents/overrides/assistant.md");
  });

  it("writes the path as a file: link", () => {
    expect(fileLink(".papote/agents/reviewer.md")).toBe("file:.papote/agents/reviewer.md");
  });
});

// What an agent wears (ui/brand/agentLook.ts): the symbol is its role, the last part of its name after a
// dot or a hyphen; the colour is its field, the plugin its name points to (the part before the dot, or a
// hyphen-separated part of a workspace agent's name, `ts`/`js` standing for typescript), in that plugin's
// mark colouring, Rust's agents in sage; no field gives the neutral grey; only a plugin's own agents carry its badge.

import { describe, expect, it } from "vitest";
import type { PluginMark } from "@bindings/PluginMark";
import { FIELD_ALIASES, FIELD_COLOURINGS, agentFieldOf, agentLookOf, agentRoleOf, type MarkedPlugins } from "../src/ui/brand/agentLook";
import { ROLE_ICONS } from "../src/ui/brand/avatarFace";
import { AGENT_PAINT, AVATAR_PAINT } from "../src/ui/brand/avatarLook";
import { iconFor } from "../src/ui/lib/Icon";

const mark = (colouring: PluginMark["colouring"]): PluginMark => ({ colouring, pieces: [{ tone: "ink", points: [[0, 0], [16, 0], [8, 16]] }] });
const RUST = mark("honey");
const TS = mark("lagoon");
const WIKI = mark("fig");
const PLUGINS: MarkedPlugins = { rust: { mark: RUST }, typescript: { mark: TS }, wiki: { mark: WIKI }, git: {}, gone: null };

describe("agentRoleOf", () => {
  it("reads the role after the last dot or hyphen", () => {
    expect(agentRoleOf("rust.debugger")).toBe("debugger");
    expect(agentRoleOf("ts-engineer")).toBe("engineer");
    expect(agentRoleOf("papote-wiki-writer")).toBe("writer");
    expect(agentRoleOf("plugin-dev.writer")).toBe("writer");
    expect(agentRoleOf("Rust.Tester")).toBe("tester");
    expect(agentRoleOf("reviewer")).toBe("reviewer");
  });

  it("is null for an unknown role, and for Object's own keys", () => {
    for (const name of ["diet-planner", "cook", "", "rust.", "x.toString", "constructor", "a-__proto__"]) expect(agentRoleOf(name), name).toBeNull();
  });
});

describe("agentFieldOf", () => {
  it("takes the part before the dot when it is a plugin of the workspace", () => {
    expect(agentFieldOf("rust.debugger", PLUGINS)).toBe("rust");
    expect(agentFieldOf("Wiki.Writer", PLUGINS)).toBe("wiki");
    expect(agentFieldOf("git.reviewer", PLUGINS)).toBe("git");
    expect(agentFieldOf("docker.engineer", PLUGINS)).toBeNull();
    expect(agentFieldOf(".writer", PLUGINS)).toBeNull();
  });

  it("takes a workspace agent's hyphen-separated part that names a plugin, or an alias of one", () => {
    expect(agentFieldOf("papote-wiki-writer", PLUGINS)).toBe("wiki");
    expect(agentFieldOf("ts-engineer", PLUGINS)).toBe("typescript");
    expect(agentFieldOf("js-tester", PLUGINS)).toBe("typescript");
    expect(agentFieldOf("rust-engineer", PLUGINS)).toBe("rust");
    for (const name of ["plugin-writer", "ux-designer", "diet-planner", "--", "toString-writer"]) expect(agentFieldOf(name, PLUGINS), name).toBeNull();
  });

  it("knows no field when the workspace's plugins are not known, or a plugin an alias names is not in it", () => {
    expect(agentFieldOf("rust.writer", null)).toBeNull();
    expect(agentFieldOf("rust.writer", undefined)).toBeNull();
    expect(agentFieldOf("ts-engineer", { rust: { mark: RUST } })).toBeNull();
    // A plugin of its own named like an alias wins over it.
    expect(agentFieldOf("ts-engineer", { ts: {}, typescript: {} })).toBe("ts");
    expect(Object.keys(FIELD_ALIASES).sort()).toEqual(["js", "ts"]);
  });
});

describe("agentLookOf", () => {
  it("gives the role's icon in the field's colouring, the same for a plugin's agent and a workspace's", () => {
    expect(agentLookOf("typescript.writer", PLUGINS)).toMatchObject({ icon: "pencil", colouring: "lagoon", field: "typescript" });
    expect(agentLookOf("ts-engineer", PLUGINS)).toMatchObject({ icon: "hard-hat", colouring: "lagoon", field: "typescript" });
    expect(agentLookOf("wiki.writer", PLUGINS).colouring).toBe(agentLookOf("papote-wiki-writer", PLUGINS).colouring);
  });

  it("dresses Rust's agents in sage, not its mark's honey", () => {
    expect(FIELD_COLOURINGS).toEqual({ rust: "sage" });
    expect(agentLookOf("rust.debugger", PLUGINS)).toMatchObject({ icon: "bug", colouring: "sage", badge: RUST });
    expect(agentLookOf("rust-engineer", PLUGINS)).toMatchObject({ colouring: "sage", badge: null });
    expect(RUST.colouring).toBe("honey");
  });

  it("gives the neutral grey and the bot to what has no field or role", () => {
    for (const name of ["plugin-writer", "ux-designer", "diet-planner", "docker.engineer", "git.reviewer"]) {
      expect(agentLookOf(name, PLUGINS).colouring, name).toBe("neutral");
    }
    expect(agentLookOf("diet-planner", PLUGINS).icon).toBe("bot");
    expect(agentLookOf("plugin-writer", PLUGINS).icon).toBe("pencil");
    expect(agentLookOf("rust.writer", null)).toEqual({ icon: "pencil", nameIcon: "pencil", colouring: "neutral", field: null, badge: null });
  });

  it("takes its file's icon and colour over the name's rule, each on its own, keeping the field and the badge", () => {
    expect(agentLookOf("wiki.writer", PLUGINS, { icon: "rocket", color: "iris" })).toEqual({ icon: "rocket", nameIcon: "pencil", colouring: "iris", field: "wiki", badge: WIKI });
    expect(agentLookOf("rust.debugger", PLUGINS, { color: "neutral" })).toMatchObject({ icon: "bug", nameIcon: "bug", colouring: "neutral", badge: RUST });
    expect(agentLookOf("diet-planner", PLUGINS, { icon: "salad" })).toMatchObject({ icon: "salad", nameIcon: "bot", colouring: "neutral" });
    expect(agentLookOf("ts-engineer", PLUGINS, {})).toEqual(agentLookOf("ts-engineer", PLUGINS));
    expect(agentLookOf("ts-engineer", PLUGINS, null)).toEqual(agentLookOf("ts-engineer", PLUGINS));
  });

  it("gives the badge to a plugin's own agents only", () => {
    expect(agentLookOf("wiki.writer", PLUGINS).badge).toBe(WIKI);
    expect(agentLookOf("papote-wiki-writer", PLUGINS).badge).toBeNull();
    expect(agentLookOf("git.reviewer", PLUGINS).badge).toBeNull();
    expect(agentLookOf("ts.writer", { typescript: { mark: TS } })).toMatchObject({ colouring: "lagoon", badge: null });
  });

  it("names only icons the shell draws, and paints every colouring", () => {
    expect(ROLE_ICONS["engineer"]).toBe("hard-hat");
    for (const name of [...Object.values(ROLE_ICONS), "bot"]) expect(iconFor(name), name).not.toBe(iconFor("no-such-icon"));
    for (const c of Object.keys(AVATAR_PAINT) as (keyof typeof AVATAR_PAINT)[]) expect(AGENT_PAINT[c]).toBe(AVATAR_PAINT[c]);
    expect(AGENT_PAINT.neutral).toMatch(/--raised-2.*--text-2/);
  });
});

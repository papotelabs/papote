import type { PluginPermissions } from "@bindings/PluginPermissions";
import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import { describe, expect, it } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import { pluginGoneFrom, tabWentAway } from "../src/plugins/slots";
import { hostFlagsOf, hostIsLarge } from "../src/state/hostLines";
import { marketItems } from "../src/state/marketplace";
import {
  MAX_TOOL_NAMES,
  addOutcomeOf,
  changeErrorText,
  grantRows,
  lendChips,
  listWords,
  nameIn,
  notFoundText,
  requiredByText,
  type ChangeContext,
} from "../src/state/pluginAdmin";

const NAMES: Record<string, string> = { demo: "Demo", "dice-faces": "Dice faces", wiki: "Wiki", git: "Git" };
const ctx = (action: ChangeContext["action"], plugin = "demo"): ChangeContext => ({
  action,
  plugin,
  workspaceName: "Dev",
  nameOf: (id) => NAMES[id] ?? id,
});
const fail = (code: number, data?: unknown, message = "server words") => new RpcFailure({ code, message, data });

const NO_PERMS: PluginPermissions = { files: { read: [], write: [], cache: [] }, programs: { always: [], detect: [] }, network: [], embed: [], secrets: [], host: [] };

function view(id: string, over: Partial<PluginView> = {}): PluginView {
  return {
    id, name: NAMES[id] ?? id, version: "1.0.0", description: "", added: null, state: "idle", keepAlive: false, error: null,
    keywords: [], warnings: [], unusableHere: [], requiredBy: [], tabs: [], status: [], cards: [], panes: [],
    commands: [], menus: [], viewers: [], search: [], links: [], slotViews: [], workspaceHas: {}, settings: null, host: [], ui: null, frames: {}, ...over,
  };
}

const D = { id: "demo", name: "Demo" };
const DF = { id: "dice-faces", name: "Dice faces" };

describe("a -32001 for a removed command output", () => {
  it("says it was removed and where the retention is set", () => {
    const text = "This output was removed: saved command outputs are kept for a limited time, see Settings › Workspace › Limits › Commands.";
    expect(notFoundText("output-removed", ctx("add"))).toBe(text);
    expect(changeErrorText(fail(codes.notFound, { reason: "output-removed" }), ctx("add"))).toBe(text);
  });
});

describe("a refusal, as a sentence naming the plugins", () => {
  it("says each rule in plain words, by name", () => {
    expect(changeErrorText(fail(codes.conflict, { reason: "already-added", plugin: D, plugins: [] }), ctx("add"))).toBe("Demo is already added to Dev.");
    expect(changeErrorText(fail(codes.conflict, { reason: "conflict", plugin: { id: "wiki", name: "Wiki" }, with: D, plugins: ["wiki", "demo"] }), ctx("add"))).toBe(
      "Demo cannot be added to Dev: Wiki conflicts with it.",
    );
    expect(changeErrorText(fail(codes.conflict, { reason: "changed", plugin: D, plugins: [] }), ctx("add"))).toBe(
      "Demo changed since this confirmation was shown. Look at what it asks for now, then confirm again.",
    );
  });

  it("says why a requirement cannot be met, with its range and version", () => {
    const req = (cause: unknown, plugin: { id: string; name?: string } = D) => fail(codes.conflict, { reason: "requirement", plugin, requires: DF, range: "^1.0", cause, plugins: ["dice-faces"] });
    expect(changeErrorText(req({ kind: "wrong-version", found: "0.9.0", wanted: "^1.0" }), ctx("add"))).toBe(
      "Demo cannot be added to Dev: it needs Dice faces ^1.0, but 0.9.0 is found.",
    );
    expect(changeErrorText(req({ kind: "missing" }), ctx("plan"))).toBe(
      "Demo cannot be added to Dev: it needs Dice faces ^1.0, which is not among the plugins found in this Papote.",
    );
    expect(changeErrorText(req({ kind: "unreadable-range" }), ctx("add"))).toBe(
      "Demo cannot be added to Dev: it asks for Dice faces at “^1.0”, a version range Papote cannot read.",
    );
    // A requirement of a requirement names the plugin that has it; a nameless ref falls back to the shell's name.
    expect(changeErrorText(req({ kind: "missing" }, { id: "wiki" }), ctx("add"))).toBe(
      "Demo cannot be added to Dev: Wiki needs Dice faces ^1.0, which is not among the plugins found in this Papote.",
    );
  });

  it("names every plugin that requires the one to remove", () => {
    const by = (refs: unknown[]) => fail(codes.conflict, { reason: "required-by", plugin: DF, by: refs, plugins: [] });
    expect(changeErrorText(by([D]), ctx("remove", "dice-faces"))).toBe("Dice faces cannot be removed from Dev: Demo requires it; remove Demo first.");
    expect(changeErrorText(by([D, { id: "wiki" }, { id: "git", name: "Git" }]), ctx("remove", "dice-faces"))).toBe(
      "Dice faces cannot be removed from Dev: Demo, Wiki and Git require it; remove Demo, Wiki and Git first.",
    );
    expect(requiredByText([D], (id) => id)).toBe("Demo requires it; remove Demo first.");
  });

  it("says what was not found, by its reason", () => {
    const nf = (reason: string) => fail(codes.notFound, { reason });
    expect(changeErrorText(nf("unknown-plugin"), ctx("add"))).toBe("Demo is not among the plugins found in this Papote.");
    expect(changeErrorText(nf("not-added"), ctx("remove"))).toBe("Demo is not added to Dev.");
    expect(changeErrorText(nf("unknown-workspace"), ctx("add"))).toBe("The workspace Dev is no longer found.");
    expect(changeErrorText(nf("unknown-card"), ctx("card"))).toBe("This card is no longer found: its conversation may have been deleted.");
    expect(changeErrorText(nf("unknown-card"), ctx("card"))).not.toBe(changeErrorText(nf("unknown-plugin"), ctx("card")));
    // No readable reason: the server's words.
    expect(changeErrorText(fail(codes.notFound, undefined, "no such thing"), ctx("add"))).toBe("no such thing");
  });

  it("covers the other codes", () => {
    expect(changeErrorText(fail(codes.pluginUnavailable, { reason: "timeout" }), ctx("add"))).toBe("Demo did not answer in time.");
    expect(changeErrorText(fail(codes.pluginUnavailable, { reason: "protocol" }), ctx("add"))).toBe("Demo answered in a way Papote could not read.");
    expect(changeErrorText(fail(codes.pluginUnavailable, { reason: "unavailable" }), ctx("add"))).toMatch(/^Demo could not be started/);
    expect(changeErrorText(fail(codes.busy), ctx("remove"))).toBe("Another change to Dev's plugins is under way. Try again in a moment.");
    expect(changeErrorText(fail(codes.invalidParams, undefined, "bad slug"), ctx("add"))).toBe("Papote refused the request: bad slug");
    expect(changeErrorText(fail(codes.disconnected), ctx("add"))).toMatch(/^Not connected/);
    expect(changeErrorText(new Error("boom"), ctx("add"))).toBe("boom");
    expect(changeErrorText("weird", ctx("add"))).toBe("Something went wrong.");
  });

  it("falls back to the server's words for data it cannot read", () => {
    expect(changeErrorText(fail(codes.conflict, { reason: "new-rule", plugin: D }, "a new rule"), ctx("add"))).toBe("a new rule");
    expect(changeErrorText(fail(codes.conflict, { reason: "new-rule" }, ""), ctx("remove"))).toBe("Demo cannot be removed from Dev.");
    // The first version's `{ reason, plugins }`, without the refs: not trusted as the rule.
    expect(changeErrorText(fail(codes.conflict, { reason: "required-by", plugins: ["demo"] }, "required"), ctx("remove"))).toBe("required");
  });

  it("joins names as words", () => {
    expect(listWords([])).toBe("");
    expect(listWords(["A"])).toBe("A");
    expect(listWords(["A", "B"])).toBe("A and B");
    expect(listWords(["A", "B", "C"])).toBe("A, B and C");
  });
});

describe("what a plugin asks for", () => {
  it("draws every line, saying none when empty", () => {
    const rows = grantRows(NO_PERMS);
    expect(rows.map((r) => [r.label, r.chips.length, r.none])).toEqual([
      ["Folders", 0, "none"],
      ["Runs", 0, "no programs"],
      ["Network", 0, "no network"],
      ["Secrets", 0, "no secrets"],
    ]);
  });

  it("lists folders with their access, programs, network, embeds and secrets", () => {
    const rows = grantRows({
      files: { read: ["${workspace}"], write: ["${workspace}/.git"], cache: ["${cache}/git"] },
      programs: { always: ["git>=2.40"], detect: ["node"] },
      network: ["https://github.com"],
      embed: ["http://localhost:*"],
      secrets: [{ id: "token", label: "GitHub token", description: "To push." }, { id: "bare", label: " ", description: "" }],
      host: [],
    });
    const by = Object.fromEntries(rows.map((r) => [r.key, r.chips]));
    expect(by.files).toEqual([
      { text: "${workspace}", note: "read" },
      { text: "${workspace}/.git", note: "read and write" },
      { text: "${cache}/git", note: "cache" },
    ]);
    expect(by.programs).toEqual([{ text: "git>=2.40", note: null }, { text: "node", note: "if the workspace uses it" }]);
    expect(by.embed).toEqual([{ text: "http://localhost:*", note: null }]);
    expect(by.secrets).toEqual([{ text: "GitHub token", note: "To push." }, { text: "bare", note: null }]);
    expect(by.host).toBeUndefined();
  });

  it("says what it asks Papote itself to do, word for word from the wiki, before the secrets", () => {
    const rows = grantRows({ ...NO_PERMS, host: ["capture.window", "capture.screen", "clipboard.write", "globalKey"] });
    expect(rows.map((r) => r.key)).toEqual(["files", "programs", "network", "host", "secrets"]);
    expect(rows.find((r) => r.key === "host")?.chips).toEqual([
      { text: "Can read what Papote shows, to take screenshots", note: null, capability: "capture.window" },
      { text: "Can read everything on your screen when you ask for a screenshot, including what Papote cannot know is secret", note: null, capability: "capture.screen" },
      { text: "Can put things on your clipboard", note: null, capability: "clipboard.write" },
      { text: "Takes a key from every program while Papote runs", note: null, capability: "globalKey" },
    ]);
  });

  it("reads the large marks the core computed, and none from a card written before them", () => {
    const flags = hostFlagsOf([{ capability: "capture.screen", large: true }, { capability: "clipboard.write", large: false }, { capability: "bogus", large: true }, "x"]);
    expect(flags).toEqual([{ capability: "capture.screen", large: true }, { capability: "clipboard.write", large: false }]);
    expect(hostIsLarge(flags, "capture.screen")).toBe(true);
    expect(hostIsLarge(flags, "clipboard.write")).toBe(false);
    expect(hostIsLarge(flags, "globalKey")).toBe(false);
    expect(hostFlagsOf(undefined)).toEqual([]);
  });

  it("reads a grant recorded before host existed as asking for none", () => {
    const old = { ...NO_PERMS } as Partial<PluginPermissions>;
    delete old.host;
    expect(grantRows(old as PluginPermissions).map((r) => r.key)).not.toContain("host");
  });
});

describe("what a plugin lends", () => {
  it("names tools, contributions and agents", () => {
    expect(
      lendChips({
        tools: ["roll", "history"],
        agents: [],
        contributions: [
          { slot: "shell.tab", name: "Dice" },
          { slot: "shell.status", name: "last roll" },
          { slot: "shell.command", name: null },
          { slot: "shell.command", name: null },
          { slot: "acme.widgets", name: null },
        ],
      }),
    ).toEqual(["2 tools: roll, history", "tab “Dice”", "status item “last roll”", "2 commands", "An entry for another plugin", "no agents"]);
  });

  it("counts the tools past the first few, and says agents when it has some", () => {
    const tools = Array.from({ length: MAX_TOOL_NAMES + 3 }, (_, i) => `t${i}`);
    const chips = lendChips({ tools, agents: ["agents/*.md"], contributions: [] });
    expect(chips[0]).toBe(`${tools.length} tools: ${tools.slice(0, MAX_TOOL_NAMES).join(", ")} and 3 more`);
    expect(chips.at(-1)).toBe("agents");
    expect(lendChips({ tools: ["one"], agents: [], contributions: [] })[0]).toBe("1 tool: one");
  });
});

describe("the add-plugin outcome and names", () => {
  it("reads only an add-plugin outcome", () => {
    expect(addOutcomeOf(null)).toBeNull();
    expect(addOutcomeOf({ choice: "resumed" })).toBeNull();
    expect(addOutcomeOf({ answers: [] })).toBeNull();
    const o = { decision: "added" as const, reason: null, alsoAdded: ["dice-faces"] };
    expect(addOutcomeOf(o)).toBe(o);
  });

  it("finds a name by own key only", () => {
    const snap = { plugins: { demo: view("demo") } };
    expect(nameIn(snap, "demo")).toBe("Demo");
    expect(nameIn(snap, "constructor")).toBe("constructor");
    expect(nameIn(undefined, "demo")).toBe("demo");
  });
});

describe("added per workspace", () => {
  it("marks a marketplace item added from the grant", () => {
    const grant = { plugin: "demo", version: "1.0.0", permissions: NO_PERMS, programPaths: {},
    programChecks: [], backend: "native" as const, componentSha256: null, addedAt: 1, allowedTools: [], power: false };
    const items = marketItems({ plugins: { demo: view("demo", { added: grant }), wiki: view("wiki") } });
    expect(items.map((i) => [i.id, i.added])).toEqual([["demo", true], ["wiki", false]]);
  });

  it("leaves a tab only when the one shown went away with its plugin", () => {
    // Shown, then gone with its plugin once the plugins are read: leave.
    expect(tabWentAway("dice", "dice", false, true, true)).toBe(true);
    // Still there, or the plugins not read yet: stay.
    expect(tabWentAway("dice", "dice", true, true, true)).toBe(false);
    expect(tabWentAway("dice", "dice", false, false, true)).toBe(false);
    // Missing while its plugin is still added (republished without its tabs for a moment): stay.
    expect(tabWentAway("dice", "dice", false, true, false)).toBe(false);
    // A mistyped address that was never shown keeps its "no tab" notice.
    expect(tabWentAway(null, "dicee", false, true, true)).toBe(false);
    expect(tabWentAway("dice", "other", false, true, true)).toBe(false);
    // `/w/<ws>` alone follows the first tab by itself.
    expect(tabWentAway(null, null, false, true, true)).toBe(false);
  });

  it("calls a plugin gone when absent, null or not added, but not when it failed", () => {
    const grant = { plugin: "dice", version: "1.0.0", permissions: {}, addedAt: "2026-01-01T00:00:00Z" } as unknown as PluginView["added"];
    const snap = (dice: PluginView | null | undefined): PluginsSnapshot => {
      const snapshot: unknown = { plugins: dice === undefined ? {} : { dice } };
      return snapshot as PluginsSnapshot;
    };
    expect(pluginGoneFrom(snap(undefined), "dice")).toBe(true);
    expect(pluginGoneFrom(snap(null), "dice")).toBe(true);
    expect(pluginGoneFrom(snap(view("dice")), "dice")).toBe(true);
    expect(pluginGoneFrom(snap(view("dice", { added: grant })), "dice")).toBe(false);
    expect(pluginGoneFrom(snap(view("dice", { state: "failed" })), "dice")).toBe(false);
    expect(pluginGoneFrom(undefined, "dice")).toBe(false);
    expect(pluginGoneFrom(snap(undefined), null)).toBe(false);
  });
});

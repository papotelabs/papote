// Settings › General › New workspaces: what Save and Use default send through `general.set`, the
// server's refusal kept as it said it, and the `general.changed` reader (the folders, the auto
// title's two settings and the automations' two counts; the auto title's state is autoTitle.test.ts's).

import type { GeneralSettingsView } from "@bindings/GeneralSettingsView";
import { describe, expect, it } from "vitest";
import { AUTOMATION_CONCURRENCY, AUTOMATION_RUNS_KEPT, agentModelOf, generalChangedOf } from "../src/api/generalWire";
import { RpcFailure, codes } from "../src/api/rpc";
import { parseIncoming } from "../src/api/incomingWire";
import { canUseDefault, countToSave, defaultPlaceholder, fieldText, folderToSave, saveNewWorkspaces } from "../src/state/generalSettings";

/** The automations' two counts as the server defaults them. */
const COUNTS = { automationConcurrency: 2, automationRunsKept: 5 };

/** A view with the auto title and the automations' counts as the server defaults them, and the folders given. */
function viewOf(folders: Pick<GeneralSettingsView, "newWorkspacesFolder" | "defaultNewWorkspacesFolder">): GeneralSettingsView {
  return { ...folders, autoTitle: true, autoTitleModel: { kind: "tier", tier: "fast" }, ...COUNTS };
}

function recorder(fail?: RpcFailure) {
  const sent: (string | null)[] = [];
  const request = (folder: string | null): Promise<GeneralSettingsView> => {
    sent.push(folder);
    if (fail) return Promise.reject(fail);
    return Promise.resolve(viewOf({ newWorkspacesFolder: folder, defaultNewWorkspacesFolder: "C:\\Users\\you\\Papote" }));
  };
  return { sent, request };
}

describe("folderToSave", () => {
  it("trims a typed path", () => {
    expect(folderToSave("  C:\\work ", null)).toEqual({ ok: true, folder: "C:\\work" });
  });
  it("has nothing to send for the saved folder", () => {
    expect(folderToSave(null, "C:\\work")).toEqual({ ok: true, folder: null });
  });
  it("refuses a blank field", () => {
    expect(folderToSave("   ", "C:\\work").ok).toBe(false);
    expect(folderToSave(null, null).ok).toBe(false);
  });
});

describe("the field", () => {
  it("shows what is typed, else the saved folder, else nothing", () => {
    expect(fieldText("x", "y")).toBe("x");
    expect(fieldText(null, "y")).toBe("y");
    expect(fieldText(null, null)).toBe("");
  });
  it("shows the default as placeholder, a hint when the home folder is unknown", () => {
    expect(defaultPlaceholder(viewOf({ newWorkspacesFolder: null, defaultNewWorkspacesFolder: "/home/a/Papote" }))).toBe("/home/a/Papote");
    expect(defaultPlaceholder(viewOf({ newWorkspacesFolder: null, defaultNewWorkspacesFolder: null }))).toBe("~/Papote");
    expect(defaultPlaceholder(null)).toBe("~/Papote");
  });
  it("offers Use default only when a folder is saved", () => {
    expect(canUseDefault(null)).toBe(false);
    expect(canUseDefault("C:\\work")).toBe(true);
  });
});

describe("saveNewWorkspaces", () => {
  it("sends the typed path", async () => {
    const r = recorder();
    expect(await saveNewWorkspaces("D:\\ws", null, false, r.request)).toEqual({ kind: "saved", folder: "D:\\ws" });
    expect(r.sent).toEqual(["D:\\ws"]);
  });
  it("sends null for Use default", async () => {
    const r = recorder();
    expect(await saveNewWorkspaces(null, "D:\\ws", true, r.request)).toEqual({ kind: "saved", folder: null });
    expect(r.sent).toEqual([null]);
  });
  it("sends nothing when nothing changed", async () => {
    const r = recorder();
    expect(await saveNewWorkspaces(null, "D:\\ws", false, r.request)).toEqual({ kind: "unchanged" });
    expect(await saveNewWorkspaces(null, null, true, r.request)).toEqual({ kind: "unchanged" });
    expect(r.sent).toEqual([]);
  });
  it("sends nothing for a blank field", async () => {
    const r = recorder();
    expect((await saveNewWorkspaces("  ", null, false, r.request)).kind).toBe("invalid");
    expect(r.sent).toEqual([]);
  });
  it("keeps the server's refusal as it said it", async () => {
    const r = recorder(new RpcFailure({ code: codes.invalidParams, message: "The folder must be an absolute path." }));
    expect(await saveNewWorkspaces("rel", null, false, r.request)).toEqual({
      kind: "failed",
      message: "The folder must be an absolute path.",
    });
  });
});

describe("general.changed", () => {
  const folders = { newWorkspacesFolder: "D:\\ws", defaultNewWorkspacesFolder: null };

  it("reads the view, the auto title and its model with it", () => {
    const tier: GeneralSettingsView = { ...folders, autoTitle: false, autoTitleModel: { kind: "tier", tier: "best" }, ...COUNTS };
    expect(generalChangedOf(tier)).toEqual(tier);
    const exact: GeneralSettingsView = { ...folders, autoTitle: true, autoTitleModel: { kind: "exact", provider: "anthropic", model: "claude-haiku-4-5" }, ...COUNTS };
    expect(generalChangedOf(exact)).toEqual(exact);
  });
  it("keeps nothing of the wire but the view's own fields", () => {
    const sent = { ...folders, autoTitle: true, autoTitleModel: { kind: "tier", tier: "fast", provider: "x" }, extra: 1 };
    expect(generalChangedOf(sent)).toEqual({ ...folders, autoTitle: true, autoTitleModel: { kind: "tier", tier: "fast" }, ...COUNTS });
  });
  it("reads a field the server omits as its default: no folder, the auto title on, the fast tier, 2 runs at once and 5 kept", () => {
    expect(generalChangedOf({})).toEqual({
      newWorkspacesFolder: null,
      defaultNewWorkspacesFolder: null,
      autoTitle: true,
      autoTitleModel: { kind: "tier", tier: "fast" },
      automationConcurrency: AUTOMATION_CONCURRENCY.default,
      automationRunsKept: AUTOMATION_RUNS_KEPT.default,
    });
    expect(generalChangedOf({ ...folders, autoTitle: false })).toEqual({ ...folders, autoTitle: false, autoTitleModel: { kind: "tier", tier: "fast" }, ...COUNTS });
  });
  it("reads the automations' two counts, whole numbers of at least 1", () => {
    expect(AUTOMATION_CONCURRENCY).toEqual({ min: 1, max: 8, default: 2 });
    expect(AUTOMATION_RUNS_KEPT).toEqual({ min: 1, max: 50, default: 5 });
    expect(generalChangedOf({ ...folders, automationConcurrency: 8, automationRunsKept: 50 })).toMatchObject({ automationConcurrency: 8, automationRunsKept: 50 });
    for (const bad of [0, -1, 2.5, "4", null, Number.NaN]) {
      expect(generalChangedOf({ ...folders, automationConcurrency: bad })).toBeNull();
      expect(generalChangedOf({ ...folders, automationRunsKept: bad })).toBeNull();
    }
  });
  it("takes a count typed in a field only as a whole number of its range", () => {
    expect(countToSave(" 4 ", AUTOMATION_CONCURRENCY)).toBe(4);
    expect(countToSave("1", AUTOMATION_CONCURRENCY)).toBe(1);
    expect(countToSave("8", AUTOMATION_CONCURRENCY)).toBe(8);
    expect(countToSave("50", AUTOMATION_RUNS_KEPT)).toBe(50);
    for (const bad of ["", "0", "9", "-2", "2.5", "2e0", "two", "0x2", "99999999999999999999"]) expect(countToSave(bad, AUTOMATION_CONCURRENCY)).toBeNull();
    expect(countToSave("51", AUTOMATION_RUNS_KEPT)).toBeNull();
  });
  it("drops anything that is not a view", () => {
    expect(generalChangedOf({ newWorkspacesFolder: 3 })).toBeNull();
    expect(generalChangedOf("x")).toBeNull();
    expect(generalChangedOf(null)).toBeNull();
    expect(generalChangedOf({ ...folders, autoTitle: "yes" })).toBeNull();
    expect(generalChangedOf({ ...folders, autoTitle: null })).toBeNull();
    expect(generalChangedOf({ ...folders, autoTitleModel: "fast" })).toBeNull();
    expect(generalChangedOf({ ...folders, autoTitleModel: null })).toBeNull();
    expect(generalChangedOf({ ...folders, autoTitleModel: { kind: "tier", tier: "tiny" } })).toBeNull();
  });
  it("reads a model only as a known tier or a named provider and model", () => {
    expect(agentModelOf({ kind: "tier", tier: "balanced" })).toEqual({ kind: "tier", tier: "balanced" });
    expect(agentModelOf({ kind: "exact", provider: "ollama", model: "library/qwen:7b" })).toEqual({ kind: "exact", provider: "ollama", model: "library/qwen:7b" });
    expect(agentModelOf({ kind: "tier" })).toBeNull();
    expect(agentModelOf({ kind: "tier", tier: "toString" })).toBeNull();
    expect(agentModelOf({ kind: "exact", provider: "ollama" })).toBeNull();
    expect(agentModelOf({ kind: "exact", provider: "", model: "m" })).toBeNull();
    expect(agentModelOf({ kind: "exact", provider: "ollama", model: 7 })).toBeNull();
    expect(agentModelOf({ kind: "inherit" })).toBeNull();
    expect(agentModelOf(["tier", "fast"])).toBeNull();
    expect(agentModelOf(null)).toBeNull();
  });
  it("arrives as a general-changed message, and a malformed one is dropped", () => {
    const text = (params: unknown) => JSON.stringify({ jsonrpc: "2.0", method: "general.changed", params });
    const view: GeneralSettingsView = { newWorkspacesFolder: null, defaultNewWorkspacesFolder: "/h/Papote", autoTitle: false, autoTitleModel: { kind: "tier", tier: "balanced" }, automationConcurrency: 3, automationRunsKept: 10 };
    expect(parseIncoming(text(view))).toEqual({ kind: "general-changed", view });
    expect(parseIncoming(text({ ...view, autoTitleModel: { kind: "exact", provider: "anthropic" } }))).toBeNull();
    expect(parseIncoming(text({ ...view, automationConcurrency: "3" }))).toBeNull();
  });
});

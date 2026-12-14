// @vitest-environment jsdom
// Ending a conversation through its working folder's end actions (state/conversationEnd.ts): whose
// actions a conversation has, which card choice opens the dialog, the dialog's values, what keeps
// its button off, and a refusal in words.

import type { Card } from "@bindings/Card";
import type { EndPlan } from "@bindings/EndPlan";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import { describe, expect, it } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import { endActionOfChoice, endActionsOf, endBlocked, endRefusalText, endValues, folderEndActions, pendingEndCard, validEdits } from "../src/state/conversationEnd";

const merge = { id: "merge", title: "End and merge into the current branch", icon: "git-merge" };
const discard = { id: "discard", title: "End and discard", danger: true };
const folder = { plugin: "git", path: ".papote/work/fix", label: "worktree papote/fix" };

function plugins(git: Record<string, unknown> | null): PluginsSnapshot {
  return { plugins: { git: git === null ? null : { id: "git", added: {}, workingFolder: [{ handler: "worktree", end: [merge, discard] }], ...git } } } as unknown as PluginsSnapshot;
}

function card(over: Record<string, unknown> = {}, data: Record<string, unknown> = {}): Card {
  return {
    id: "k1", conversationId: "c", owner: "papote", toolCallId: "t", turnId: "r", createdAt: 0, settledAt: null,
    fallback: "", status: "pending", outcome: null, kind: "confirmation",
    data: {
      source: "plugin", action: "Finish papote/fix", details: "", why: "hard-to-undo", plugin: { id: "git", name: "Git" },
      choices: [{ id: "push", title: "End and push to a branch" }, { id: "merge", title: "End and merge" }, { id: "later", title: "Later" }],
      ...data,
    },
    ...over,
  } as unknown as Card;
}
type Confirmation = Extract<Card, { kind: "confirmation" }>;

describe("endActionsOf", () => {
  const own = { workingFolder: folder, ownWorkingFolder: true };
  it("gives the actions of the plugin that made the folder", () => {
    expect(endActionsOf(own, plugins({}))).toEqual([merge, discard]);
  });
  it("gives none without a folder, or once that plugin is gone, removed or fills no more", () => {
    expect(endActionsOf({}, plugins({}))).toEqual([]);
    expect(endActionsOf({ ownWorkingFolder: true }, plugins({}))).toEqual([]);
    expect(endActionsOf(own, undefined)).toEqual([]);
    expect(endActionsOf(own, plugins(null))).toEqual([]);
    expect(endActionsOf(own, plugins({ added: null }))).toEqual([]);
    expect(endActionsOf(own, plugins({ workingFolder: [] }))).toEqual([]);
    expect(endActionsOf({ ...own, workingFolder: { ...folder, plugin: "other" } }, plugins({}))).toEqual([]);
  });
  it("gives none for a folder the conversation does not own, whose filler still declares them", () => {
    // Prepared by an agent in its caller's folder, or proposed in one: `ownWorkingFolder` false or absent.
    expect(endActionsOf({ workingFolder: folder }, plugins({}))).toEqual([]);
    expect(endActionsOf({ workingFolder: folder, ownWorkingFolder: false }, plugins({}))).toEqual([]);
    expect(folderEndActions({ workingFolder: folder }, plugins({}))).toEqual([merge, discard]);
  });
});

describe("the card's choices", () => {
  const c = card() as Confirmation;
  it("opens the dialog for a choice naming an end action of the folder's own plugin", () => {
    expect(endActionOfChoice(c, "merge", "git", [merge, discard])).toEqual(merge);
  });
  it("answers directly any other choice, another plugin's card, or the agent's", () => {
    expect(endActionOfChoice(c, "later", "git", [merge, discard])).toBeUndefined();
    expect(endActionOfChoice(c, "merge", "files", [merge, discard])).toBeUndefined();
    expect(endActionOfChoice(c, "merge", undefined, [merge, discard])).toBeUndefined();
    expect(endActionOfChoice(card({}, { source: "agent", plugin: undefined }) as Confirmation, "merge", "git", [merge])).toBeUndefined();
  });
  it("finds the pending card of the folder's plugin offering an action, for the key `end`", () => {
    expect(pendingEndCard({ k1: card() }, "git", "push")).toBe("k1");
    expect(pendingEndCard({ k1: card() }, "git", "discard")).toBeNull();
    expect(pendingEndCard({ k1: card({ status: "answered" }) }, "git", "push")).toBeNull();
    expect(pendingEndCard({ k1: card() }, "files", "push")).toBeNull();
    expect(pendingEndCard({ k1: card({ owner: "git" }) }, "git", "push")).toBeNull();
  });
});

describe("the dialog's values and button", () => {
  const plan = (over: Partial<EndPlan> = {}): EndPlan => ({
    summary: "",
    warnings: [],
    blockers: [],
    options: [
      { id: "how", title: "How", kind: "choice", value: "squash", choices: [{ id: "squash", title: "Squash" }, { id: "rebase", title: "Rebase" }] },
      { id: "message", title: "Commit message", kind: "multiline", value: "Fix", required: true },
      { id: "understand", title: "I understand", kind: "check", value: false, required: true },
    ],
    ...over,
  });

  it("takes the plan's values, with the person's edits over them", () => {
    expect(endValues(plan().options, { how: "rebase" })).toEqual({ how: "rebase", message: "Fix", understand: false });
  });
  it("keeps the button off for a blocker, an unticked required tick or an empty required text", () => {
    expect(endBlocked(plan({ blockers: [{ reason: "dirty", message: "Commit first" }] }), { message: "x", understand: true })).toBe("Commit first");
    expect(endBlocked(plan(), { message: "Fix", understand: false })).toBe("I understand first");
    expect(endBlocked(plan(), { message: "  ", understand: true })).toBe("Commit message first");
    expect(endBlocked(plan(), { message: "Fix", understand: true })).toBeNull();
  });
  it("says a refusal in the plugin's words", () => {
    const refusal = new RpcFailure({ code: codes.conflict, message: "end refused", data: { reason: "conflicts", message: "src/a.rs conflicts" } });
    expect(endRefusalText(refusal)).toBe("src/a.rs conflicts");
    expect(endRefusalText(new RpcFailure({ code: codes.conflict, message: "it is working" }))).toBe("it is working");
    expect(endRefusalText(new Error("boom"))).toBe("boom");
  });
});

describe("validEdits", () => {
  const options = [
    { id: "mode", title: "Mode", kind: "choice", value: "main", choices: [{ id: "main", title: "Main" }] },
    { id: "message", title: "Message", kind: "text", value: "" },
    { id: "how", title: "How", kind: "choice", value: "squash", choices: [{ id: "squash", title: "Squash" }, { id: "rebase", title: "Rebase" }] },
  ] as EndPlan["options"];
  it("drops an edit whose choice the refreshed plan no longer offers, and keeps the valid ones", () => {
    expect(validEdits(options, { mode: "dev", message: "Fix", how: "rebase" })).toEqual({ message: "Fix", how: "rebase" });
    expect(endValues(options, validEdits(options, { mode: "dev" })).mode).toBe("main");
  });
});

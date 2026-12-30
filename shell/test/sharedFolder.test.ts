// @vitest-environment jsdom
// A conversation that works in a folder it does not own (state/sharedFolder.ts): the rule, the
// line that says whose the folder is, where a conversation works, and what its menus offer: no end
// action (merge, push, discard), a plain End that says the folder stays.

import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import { describe, expect, it } from "vitest";
import { endActionsOf } from "../src/state/conversationEnd";
import { conversationOffers } from "../src/state/conversationMenu";
import { sharedFolderEndDetail, sharedFolderNote, sharesFolder, workPlace } from "../src/state/sharedFolder";
import { headEntries, type HeadActions } from "../src/ui/dock/dockMenus";
import { SEPARATOR, isSubmenu, type MenuAction } from "../src/ui/lib/contextMenu";

const folder = { plugin: "git", path: ".papote/work/fix", label: "worktree papote/fix" };
const by = { conversation: "c_caller", agent: "rust.writer", sharedFolder: true };
const merge = { id: "merge", title: "End and merge into the current branch" };
const discard = { id: "discard", title: "End and discard", danger: true };
const plugins = { plugins: { git: { id: "git", added: {}, workingFolder: [{ handler: "worktree", end: [merge, discard] }] } } } as unknown as PluginsSnapshot;

describe("sharesFolder", () => {
  it("is a folder the conversation has and does not own", () => {
    expect(sharesFolder({ workingFolder: folder })).toBe(true);
    expect(sharesFolder({ workingFolder: folder, ownWorkingFolder: false })).toBe(true);
  });
  it("is not its own folder, nor the workspace folder, nor a folder still to be made", () => {
    expect(sharesFolder({ workingFolder: folder, ownWorkingFolder: true })).toBe(false);
    expect(sharesFolder({})).toBe(false);
    expect(sharesFolder({ ownWorkingFolder: true })).toBe(false);
  });
});

describe("the line that says whose the folder is", () => {
  it("says the folder was made for another conversation, or not made for this one", () => {
    expect(sharedFolderNote({ workingFolder: folder, preparedBy: by })).toContain("made for another conversation");
    expect(sharedFolderNote({ workingFolder: folder })).toContain("was not made for this conversation");
    expect(sharedFolderEndDetail({ workingFolder: folder, preparedBy: by })).toBe("the folder stays with the conversation it was made for");
  });
  it("never names the conversation that prepared it as the owner: in a chain, it may share the folder too", () => {
    // A owns the folder; B, prepared in it, prepares C there: C's preparer is B, which cannot end it.
    const chained = { workingFolder: folder, preparedBy: { ...by, conversation: "c_b" } };
    expect(sharedFolderNote(chained)).not.toContain("prepared");
    expect(sharedFolderEndDetail(chained)).not.toContain("prepared");
  });
  it("names no owner for a folder none has: one a plugin proposed, shared by a conversation prepared there", () => {
    // The core sets `sharedFolder` only when a conversation owns the folder.
    const unowned = { workingFolder: folder, preparedBy: { ...by, sharedFolder: false } };
    expect(sharedFolderNote(unowned)).toContain("was not made for this conversation");
    expect(sharedFolderNote(unowned)).not.toContain("another conversation");
    expect(sharedFolderEndDetail(unowned)).toBe("the folder stays: it was not made for this conversation");
  });
  it("is nothing for a conversation that owns its folder or has none", () => {
    expect(sharedFolderNote({ workingFolder: folder, ownWorkingFolder: true, preparedBy: by })).toBeNull();
    expect(sharedFolderNote({ preparedBy: { ...by, sharedFolder: false } })).toBeNull();
    expect(sharedFolderEndDetail({})).toBeNull();
  });
});

describe("workPlace", () => {
  it("tells a shared folder, its own, its own still to be made, and the workspace folder", () => {
    expect(workPlace({ workingFolder: folder })).toEqual({ kind: "shared", folder });
    expect(workPlace({ workingFolder: folder, ownWorkingFolder: true })).toEqual({ kind: "own", folder });
    expect(workPlace({ ownWorkingFolder: true })).toEqual({ kind: "own-pending" });
    expect(workPlace({})).toEqual({ kind: "workspace" });
    expect(workPlace({ ownWorkingFolder: false })).toEqual({ kind: "workspace" });
  });
});

describe("the menus of a conversation in a folder it does not own", () => {
  const place = { frame: "dev", full: false };
  const noop = () => undefined;
  const act: HeadActions = { resume: noop, fullView: noop, worktree: noop, move: noop, compact: noop, compactWith: noop, learn: noop, exportFile: noop, setState: noop, end: noop, rename: noop, editTags: noop, remove: noop };
  const shared = { workspace: "dev", state: "your-turn" as const, workingFolder: folder, preparedBy: by };
  const owner = { ...shared, ownWorkingFolder: true, preparedBy: undefined };

  it("offer no end action, and a plain End that says the folder stays", () => {
    const offers = conversationOffers(shared, place, endActionsOf(shared, plugins));
    expect(offers.ends).toEqual([]);
    expect(offers.states).toEqual([
      { action: "done", to: "done", why: null },
      { action: "ended", to: "ended", why: null, detail: "the folder stays with the conversation it was made for" },
    ]);
    const entries = headEntries(offers, act, "l", "c", noop).filter((e): e is MenuAction => e !== SEPARATOR && !isSubmenu(e));
    expect(entries.some((e) => e.id.startsWith("end-"))).toBe(false);
    const end = entries.find((e) => e.id === "state-ended");
    expect(end).toMatchObject({ disabled: false, detail: "the folder stays with the conversation it was made for" });
  });

  it("keep what to do first on the disabled End while a turn runs", () => {
    const offers = conversationOffers({ ...shared, state: "working" }, place, endActionsOf(shared, plugins));
    expect(offers.states).toEqual([{ action: "ended", to: "ended", why: "stop it first" }]);
  });

  it("are the owner's as before: its end actions in place of End", () => {
    const offers = conversationOffers(owner, place, endActionsOf(owner, plugins));
    expect(offers.ends.map((e) => e.id)).toEqual(["merge", "discard"]);
    expect(offers.states).toEqual([{ action: "done", to: "done", why: null }]);
  });
});

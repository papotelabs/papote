// Editing a conversation's tags from its menus (state/conversationTags.ts): the rule applied as the
// person types, what a refusal says, the Edit tags… item after Rename…, and a tag's Remove tag.

import { describe, expect, it, vi } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import {
  TAGS_MAX, normaliseTag, normaliseTags, submitConversationTags, tagsFailure, tagsWhy, withoutTag,
} from "../src/state/conversationTags";
import { conversationOffers } from "../src/state/conversationMenu";
import { headEntries, tagEntries } from "../src/ui/dock/dockMenus";
import { SEPARATOR, isSubmenu, type MenuAction, type MenuEntry } from "../src/ui/lib/contextMenu";

const explain = (e: unknown) => `explained: ${e instanceof Error ? e.message : String(e)}`;
const fail = (code: number, message = "server words") => new RpcFailure({ code, message, data: undefined });
const noop = () => undefined;
const find = (entries: readonly MenuEntry[], id: string): MenuAction | undefined =>
  entries.find((e): e is MenuAction => e !== SEPARATOR && !isSubmenu(e) && e.id === id);
const ids = (entries: readonly MenuEntry[]) => entries.map((e) => (e === SEPARATOR ? "|" : isSubmenu(e) ? e.id : e.id));

describe("the tag rule", () => {
  it("lower-cases, trims and turns spaces into one dash", () => {
    expect(normaliseTag("  Needs   Review ")).toBe("needs-review");
    expect(normaliseTag("Bug")).toBe("bug");
  });
  it("drops empty and repeated tags, and stops at 12", () => {
    expect(normaliseTags(["Bug", "bug", " ", "UI work"])).toEqual(["bug", "ui-work"]);
    const many = Array.from({ length: 15 }, (_, i) => `t${i}`);
    expect(normaliseTags(many)).toHaveLength(TAGS_MAX);
  });
  it("removes one tag and keeps the others in order", () => {
    expect(withoutTag(["a", "b", "c"], "b")).toEqual(["a", "c"]);
  });
});

describe("tagsWhy", () => {
  it("forbids a running turn, a waiting card and a hidden automated run", () => {
    expect(tagsWhy({ state: "working" })).toBe("wait for the turn to finish");
    expect(tagsWhy({ state: "needs-you" })).toBe("wait for the turn to finish");
    expect(tagsWhy({ state: "done", automation: { plugin: "dashboard", key: "notes" } })).toBe("an automated run is read only");
    for (const state of ["your-turn", "done", "ended"] as const) expect(tagsWhy({ state })).toBeNull();
  });
});

describe("tagsFailure", () => {
  it("says the server's words for a refused list", () => {
    expect(tagsFailure(fail(codes.invalidParams, "13 tags; at most 12"), explain)).toBe("These tags are refused: 13 tags; at most 12");
  });
  it("tells to wait for a running turn, and leaves the rest to the shell's words", () => {
    expect(tagsFailure(fail(codes.conflict), explain)).toBe("Wait for the turn to finish, then edit the tags.");
    expect(tagsFailure(new Error("down"), explain)).toBe("explained: down");
  });
});

describe("submitConversationTags", () => {
  it("sends the whole list normalised, and answers the server's list", async () => {
    const setTags = vi.fn().mockResolvedValue(["bug", "needs-review"]);
    expect(await submitConversationTags("c_1", ["Bug", "Needs Review", "bug"], setTags, explain)).toEqual({ kind: "done", tags: ["bug", "needs-review"] });
    expect(setTags).toHaveBeenCalledWith("c_1", ["bug", "needs-review"]);
  });
  it("sends an empty list to clear", async () => {
    const setTags = vi.fn().mockResolvedValue([]);
    await submitConversationTags("c_1", [], setTags, explain);
    expect(setTags).toHaveBeenCalledWith("c_1", []);
  });
  it("says a refusal of the server", async () => {
    const setTags = vi.fn().mockRejectedValue(fail(codes.invalidParams, "a tag is over 32 characters"));
    expect(await submitConversationTags("c_1", ["x"], setTags, explain)).toEqual({ kind: "failed", error: "These tags are refused: a tag is over 32 characters" });
  });
});

describe("the Edit tags… item", () => {
  const act = { resume: noop, fullView: noop, worktree: noop, move: noop, compact: noop, compactWith: noop, learn: noop, exportFile: noop, setState: noop, end: noop, rename: noop, editTags: noop, remove: noop };
  it("comes right after Rename…, enabled on the person's turn, and opens the dialog", () => {
    const editTags = vi.fn();
    const offers = conversationOffers({ workspace: "dev", state: "your-turn" }, { frame: "dev", full: false });
    const entries = headEntries(offers, { ...act, editTags }, "l", "c", noop);
    const at = ids(entries).indexOf("rename");
    expect(ids(entries)[at + 1]).toBe("edit-tags");
    const item = find(entries, "edit-tags");
    expect(item?.label).toBe("Edit tags…");
    expect(item?.disabled).toBe(false);
    item?.run();
    expect(editTags).toHaveBeenCalledOnce();
  });
  it("is disabled, with why, while a turn runs", () => {
    const offers = conversationOffers({ workspace: "dev", state: "working" }, { frame: "dev", full: false });
    const item = find(headEntries(offers, act, "l", "c", noop), "edit-tags");
    expect(item?.disabled).toBe(true);
    expect(item?.detail).toBe("wait for the turn to finish");
  });
});

describe("a tag's menu", () => {
  it("has Copy tag alone without a conversation to act on", () => {
    expect(ids(tagEntries("bug", noop))).toEqual(["copy-tag"]);
  });
  it("has Remove tag after Copy tag, running the removal", () => {
    const run = vi.fn();
    const entries = tagEntries("bug", noop, { why: null, run });
    expect(ids(entries)).toEqual(["copy-tag", "remove-tag"]);
    const item = find(entries, "remove-tag");
    expect(item?.label).toBe("Remove tag");
    item?.run();
    expect(run).toHaveBeenCalledOnce();
  });
  it("greys Remove tag with why when the tags cannot be edited now", () => {
    const item = find(tagEntries("bug", noop, { why: "wait for the turn to finish", run: noop }), "remove-tag");
    expect(item?.disabled).toBe(true);
    expect(item?.detail).toBe("wait for the turn to finish");
  });
});

// Renaming a conversation from its menus: the title's rule, the refusal words and the items.

import { describe, expect, it, vi } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import { RENAME_WAIT, TITLE_MAX, cleanTitle, renameFailure, renameWhy, submitConversationRename, titleProblem } from "../src/state/conversationRename";
import { conversationOffers } from "../src/state/conversationMenu";
import { headEntries } from "../src/ui/dock/dockMenus";
import { SEPARATOR, isSubmenu, type MenuAction, type MenuEntry } from "../src/ui/lib/contextMenu";

const explain = (e: unknown) => `explained: ${e instanceof Error ? e.message : String(e)}`;
const fail = (code: number, message = "server words") => new RpcFailure({ code, message, data: undefined });

describe("the title", () => {
  it("is trimmed, and nothing left is refused", () => {
    expect(cleanTitle("  A title ")).toBe("A title");
    expect(cleanTitle("   ")).toBeNull();
    expect(titleProblem("  ")).toBe("Type a title.");
  });
  it("takes 60 characters and refuses 61", () => {
    expect(TITLE_MAX).toBe(60);
    expect(titleProblem("x".repeat(60))).toBeNull();
    expect(titleProblem("x".repeat(61))).toBe("A title is at most 60 characters.");
    expect(titleProblem(` ${"x".repeat(60)} `)).toBeNull();
  });
  it("is one line", () => {
    expect(titleProblem("a\nb")).toBe("A title is one line.");
  });
});

describe("renameWhy", () => {
  it("forbids a running turn and a waiting card only", () => {
    expect(renameWhy("working")).not.toBeNull();
    expect(renameWhy("needs-you")).not.toBeNull();
    for (const s of ["your-turn", "done", "ended"] as const) expect(renameWhy(s)).toBeNull();
  });
});

describe("renameFailure", () => {
  it("tells to wait for a running turn", () => {
    expect(renameFailure(fail(codes.conflict), explain)).toBe(RENAME_WAIT);
    expect(RENAME_WAIT).toBe("Wait for the turn to finish, then rename.");
  });
  it("says the server's words for a refused title", () => {
    expect(renameFailure(fail(codes.invalidParams, "title is quoted"), explain)).toContain("title is quoted");
  });
  it("leaves any other failure to the shell's words", () => {
    expect(renameFailure(fail(codes.notFound, "gone"), explain)).toBe("explained: gone");
    expect(renameFailure(new Error("down"), explain)).toBe("explained: down");
  });
});

describe("submitConversationRename", () => {
  it("sends the trimmed title", async () => {
    const rename = vi.fn().mockResolvedValue(undefined);
    expect(await submitConversationRename("c_1", "  New  ", rename, explain)).toEqual({ kind: "done" });
    expect(rename).toHaveBeenCalledWith("c_1", "New");
  });
  it("refuses an empty or long title before any call", async () => {
    const rename = vi.fn();
    expect((await submitConversationRename("c_1", " ", rename, explain)).kind).toBe("invalid");
    expect((await submitConversationRename("c_1", "x".repeat(61), rename, explain)).kind).toBe("invalid");
    expect(rename).not.toHaveBeenCalled();
  });
  it("says a refusal of the server", async () => {
    const rename = vi.fn().mockRejectedValue(fail(codes.conflict));
    expect(await submitConversationRename("c_1", "New", rename, explain)).toEqual({ kind: "failed", error: RENAME_WAIT });
  });
});

describe("the Rename… item", () => {
  const noop = () => undefined;
  const act = { resume: noop, fullView: noop, worktree: noop, move: noop, compact: noop, compactWith: noop, learn: noop, exportFile: noop, setState: noop, end: noop, rename: noop, editTags: noop, remove: noop };
  const find = (entries: readonly MenuEntry[], id: string): MenuAction | undefined =>
    entries.find((e): e is MenuAction => e !== SEPARATOR && !isSubmenu(e) && e.id === id);
  it("is enabled on the person's turn and opens the dialog", () => {
    const rename = vi.fn();
    const offers = conversationOffers({ workspace: "dev", state: "your-turn" }, { frame: "dev", full: false });
    const item = find(headEntries(offers, { ...act, rename }, "l", "c", noop), "rename");
    expect(item?.disabled).toBe(false);
    item?.run();
    expect(rename).toHaveBeenCalledOnce();
  });
  it("is disabled, with why, while a turn runs", () => {
    const offers = conversationOffers({ workspace: "dev", state: "working" }, { frame: "dev", full: false });
    const item = find(headEntries(offers, act, "l", "c", noop), "rename");
    expect(item?.disabled).toBe(true);
    expect(item?.detail).toBe("wait for the turn to finish");
  });
});

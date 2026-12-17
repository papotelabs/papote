// What the conversation menus offer (the ⋯ menu and the list rows' right-click menu).

import type { ConversationState } from "@bindings/ConversationState";
import type { WorkingFolder } from "@bindings/WorkingFolder";
import { describe, expect, it } from "vitest";
import { canMove, conversationOffers } from "../src/state/conversationMenu";
import { worktreeTarget } from "../src/state/pluginAddress";

const turn = "your-turn" as const;

describe("conversationOffers", () => {
  it("offers the full view on Home's panel only", () => {
    expect(conversationOffers({ workspace: null, state: turn }, { frame: null, full: false }).fullView).toBe(true);
    expect(conversationOffers({ workspace: null, state: turn }, { frame: null, full: true }).fullView).toBe(false);
    expect(conversationOffers({ workspace: "dev", state: turn }, { frame: "dev", full: false }).fullView).toBe(false);
  });

  it("gives both menus the same full-view rule: none on /conversations, open or not", () => {
    // The ⋯ menu of the conversation open in the full view's page, and a row of its list.
    const onPage = { frame: null, full: true };
    const panel = { frame: null, full: false };
    expect(conversationOffers({ workspace: null, state: turn }, onPage).fullView).toBe(false);
    expect(conversationOffers({ workspace: "dev", state: turn }, onPage).fullView).toBe(false);
    expect(conversationOffers({ workspace: "dev", state: turn }, panel).fullView).toBe(true);
  });

  it("offers a move only outside any workspace", () => {
    expect(conversationOffers({ workspace: null, state: turn }, { frame: null, full: true }).move).toBe(true);
    expect(conversationOffers({ workspace: "dev", state: turn }, { frame: null, full: false }).move).toBe(false);
    expect(conversationOffers({ workspace: "dev", state: turn }, { frame: "dev", full: false }).move).toBe(false);
  });
});

describe("conversationOffers: the worktree item", () => {
  const folder = (path: string) => ({ path, label: "worktree x", plugin: "git" }) as WorkingFolder;
  const offer = (workingFolder: WorkingFolder | undefined, worktree?: string | null, workspace: string | null = "dev") =>
    conversationOffers({ workspace, state: turn, workingFolder }, { frame: workspace, full: false, worktree }).worktree;

  it("offers none without a working folder, or outside .papote/work", () => {
    expect(offer(undefined)).toBeNull();
    expect(offer(folder("code/dev"))).toBeNull();
    expect(offer(folder(".papote/other/feature"))).toBeNull();
    expect(offer(folder(".papote/work/feature/sub"))).toBeNull();
    expect(offer(folder(".papote/work/Bad_Slug"))).toBeNull();
    expect(offer(folder(".papote/work"))).toBeNull();
  });
  it("offers none for a folder below another folder: Files resolves the slug from the workspace root", () => {
    expect(offer(folder("subproject/.papote/work/feature"))).toBeNull();
    expect(offer(folder("/home/me/dev/.papote/work/feature"))).toBeNull();
  });
  it("offers none outside a workspace", () => {
    expect(offer(folder(".papote/work/feature"), null, null)).toBeNull();
  });
  it("offers to show a worktree under .papote/work, with either slash", () => {
    expect(offer(folder(".papote/work/feature-x"))).toEqual({ slug: "feature-x", shown: false });
    expect(offer(folder(".papote\\work\\feature-x\\"), "other")).toEqual({ slug: "feature-x", shown: false });
    expect(offer(folder("./.papote/work/feature-x"))).toEqual({ slug: "feature-x", shown: false });
  });
  it("offers the main checkout when the tabs already show it", () => {
    expect(offer(folder(".papote/work/feature-x"), "feature-x")).toEqual({ slug: "feature-x", shown: true });
  });
  it("counts the worktree as shown only in the conversation's own workspace", () => {
    const shownAt = (frame: string | null) =>
      conversationOffers({ workspace: "dev", state: turn, workingFolder: folder(".papote/work/feature-x") }, { frame, full: frame === null, worktree: "feature-x" }).worktree;
    expect(shownAt("dev")).toEqual({ slug: "feature-x", shown: true });
    expect(shownAt(null)).toEqual({ slug: "feature-x", shown: false });
    expect(shownAt("other")).toEqual({ slug: "feature-x", shown: false });
  });
});

describe("worktreeTarget", () => {
  it("sets or removes ?wt on the current address, keeping the rest", () => {
    expect(worktreeTarget("/w/dev/files/a/b?c=c_1&x=1", "dev", "dev", "c_1", "wt-1")).toBe("/w/dev/files/a/b?c=c_1&x=1&wt=wt-1");
    expect(worktreeTarget("/w/dev/git?wt=wt-1&c=c_1", "dev", "dev", "c_1", null)).toBe("/w/dev/git?c=c_1");
  });
  it("goes to the workspace's address elsewhere", () => {
    expect(worktreeTarget("/", null, "dev", "c_1", "wt-1")).toBe("/w/dev?c=c_1&wt=wt-1");
    expect(worktreeTarget("/w/other/files", "other", "dev", "c_1", "wt-1")).toBe("/w/dev?c=c_1&wt=wt-1");
  });
});

describe("conversationOffers: the state items and Delete", () => {
  const place = { frame: "dev", full: false };
  /** Each item as `action→state`, with `(why)` when it shows disabled. */
  const items = (state: ConversationState) =>
    conversationOffers({ workspace: "dev", state }, place).states.map((s) => `${s.action}→${s.to}${s.why === null ? "" : ` (${s.why})`}`);
  const deleteWhy = (state: ConversationState) => conversationOffers({ workspace: "dev", state }, place).deleteWhy;

  it("offers the transitions conversation.setState allows from the person's turn, done and ended", () => {
    expect(items("your-turn")).toEqual(["done→done", "ended→ended"]);
    expect(items("done")).toEqual(["reopen→your-turn", "ended→ended"]);
    // An ended conversation is reopened, never marked done.
    expect(items("ended")).toEqual(["reopen→your-turn"]);
  });

  it("shows End alone, disabled with what to do first, while a turn runs or waits on a card", () => {
    expect(items("working")).toEqual(["ended→ended (stop it first)"]);
    expect(items("needs-you")).toEqual(["ended→ended (answer it first)"]);
  });

  it("never sets the engine's own states", () => {
    const states: ConversationState[] = ["your-turn", "working", "needs-you", "done", "ended"];
    for (const state of states) {
      for (const offer of conversationOffers({ workspace: null, state }, place).states) {
        expect(["done", "ended", "your-turn"]).toContain(offer.to);
      }
    }
  });

  it("disables Delete only while a turn runs: a waiting conversation can be deleted", () => {
    expect(deleteWhy("working")).toBe("stop it first");
    expect(deleteWhy("needs-you")).toBeNull();
    expect(deleteWhy("your-turn")).toBeNull();
    expect(deleteWhy("done")).toBeNull();
    expect(deleteWhy("ended")).toBeNull();
  });

  it("moves a conversation on the person's turn or once done, not otherwise", () => {
    expect(canMove("your-turn")).toBe(true);
    expect(canMove("done")).toBe(true);
    expect(canMove("working")).toBe(false);
    expect(canMove("needs-you")).toBe(false);
    expect(canMove("ended")).toBe(false);
  });
});

describe("conversationOffers: end actions of the working folder", () => {
  const place = { frame: "dev", full: false };
  const ends = [{ id: "merge", title: "End and merge into the current branch" }, { id: "discard", title: "End and discard", danger: true }];
  const offer = (state: ConversationState) => conversationOffers({ workspace: "dev", state }, place, ends);
  const actions = (state: ConversationState) => offer(state).states.map((s) => s.action);

  it("replaces End conversation on the person's turn and once done", () => {
    expect(actions("your-turn")).toEqual(["done"]);
    expect(offer("your-turn").ends.map((e) => e.id)).toEqual(["merge", "discard"]);
    expect(actions("done")).toEqual(["reopen"]);
    expect(offer("done").ends).toHaveLength(2);
  });

  it("keeps the one disabled End while a turn runs or a card waits, and none once ended", () => {
    expect(offer("working").states).toEqual([{ action: "ended", to: "ended", why: "stop it first" }]);
    expect(offer("working").ends).toEqual([]);
    expect(offer("needs-you").states.map((s) => s.why)).toEqual(["answer it first"]);
    expect(offer("needs-you").ends).toEqual([]);
    expect(actions("ended")).toEqual(["reopen"]);
    expect(offer("ended").ends).toEqual([]);
  });

  it("offers the plain End when the folder's filler declares none", () => {
    const plain = conversationOffers({ workspace: "dev", state: "your-turn" }, place, []);
    expect(plain.states.map((s) => s.action)).toEqual(["done", "ended"]);
    expect(plain.ends).toEqual([]);
  });
});

// What the conversation menus offer (the ⋯ menu and the list rows' right-click menu).

import type { ConversationState } from "@bindings/ConversationState";
import { describe, expect, it } from "vitest";
import { canMove, conversationOffers } from "../src/state/conversationMenu";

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

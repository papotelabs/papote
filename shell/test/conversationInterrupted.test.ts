// A conversation cut off by a restart (state `interrupted`): its label, where it counts as Needs you
// (chips, counts, search, sorting, the agents list), its Resume item (shown only then, first in the
// menu) and the `conversation.resume` request behind it.

import type { Conversation } from "@bindings/Conversation";
import { afterEach, describe, expect, it, vi } from "vitest";
import { agentsGroups } from "../src/state/agentsMenu";
import { connection, resumeConversation } from "../src/state/client";
import { compactable } from "../src/state/compactAfterStop";
import { CONVERSATION_SORTS } from "../src/state/conversationOrder";
import { filterByStates, matchesStates, stateCounts, toggledState } from "../src/state/conversationFilter";
import { OUTSIDE_LABEL, type ConversationGroup } from "../src/state/conversationGroups";
import { conversationOffers } from "../src/state/conversationMenu";
import { chipState, matchesQuery, parseQuery, statesNamed } from "../src/state/conversationQuery";
import { STATE_LABEL } from "../src/state/format";
import { sendMode } from "../src/state/queued";
import { canStop } from "../src/state/stop";
import { SEPARATOR, isSubmenu, type MenuAction } from "../src/ui/lib/contextMenu";
import { headEntries } from "../src/ui/dock/dockMenus";
import { ST } from "../src/ui/dock/look";

function conv(id: string, over: Partial<Conversation> = {}): Conversation {
  return {
    id, workspace: null, title: id, state: "your-turn", agent: "assistant", provider: "anthropic", model: "claude-haiku",
    effort: null, costMicros: 0, createdAt: 0, updatedAt: 0, tags: [], approvalMode: "ask-large", messageCount: 0, modelChosen: false, effortChosen: false,
    ...over,
  };
}

const noop = () => undefined;
const act = { resume: noop, fullView: noop, worktree: noop, move: noop, compact: noop, compactWith: noop, learn: noop, exportFile: noop, setState: noop, end: noop, rename: noop, editTags: noop, remove: noop };
const place = { frame: "dev", full: false };
const idsOf = (entries: ReturnType<typeof headEntries>) => entries.map((e) => (e === SEPARATOR ? "|" : e.id));

afterEach(() => { vi.restoreAllMocks(); });

describe("how interrupted looks", () => {
  it("has its own label and a glyph that reads without colour", () => {
    expect(STATE_LABEL.interrupted).toEqual({ mark: "↯", text: "Interrupted" });
    const marks = Object.values(STATE_LABEL).map((l) => l.mark);
    expect(new Set(marks).size).toBe(marks.length);
    expect(ST.interrupted).toContain("text-pending-text");
  });
});

describe("interrupted counts as Needs you", () => {
  const rows = [conv("a", { state: "interrupted" }), conv("b", { state: "needs-you" }), conv("c")];
  const groups: ConversationGroup[] = [{ slug: null, name: OUTSIDE_LABEL, rows }];

  it("maps to the Needs you chip", () => {
    expect(chipState("interrupted")).toBe("needs-you");
    expect(chipState("working")).toBe("working");
  });
  it("is counted in Needs you's chip and in All", () => {
    expect(stateCounts(rows)).toEqual({ all: 3, "needs-you": 2, "your-turn": 1, working: 0, done: 0, ended: 0 });
  });
  it("stays in view when Needs you is picked", () => {
    expect(matchesStates(rows[0] as Conversation, ["needs-you"])).toBe(true);
    expect(matchesStates(rows[0] as Conversation, ["done"])).toBe(false);
    expect(filterByStates(groups, ["needs-you"]).flatMap((g) => g.rows.map((c) => c.id))).toEqual(["a", "b"]);
    expect(toggledState([], "needs-you")).toEqual(["needs-you"]);
  });
  it("is found by `status:interrupted` and `status:needs`", () => {
    expect(statesNamed("interrupted")).toEqual(["needs-you"]);
    expect(statesNamed("needs")).toEqual(["needs-you"]);
    const q = parseQuery("status:interrupted");
    expect(matchesQuery(rows[0] as Conversation, q, "", "")).toBe(true);
    expect(matchesQuery(rows[2] as Conversation, q, "", "")).toBe(false);
  });
  it("sorts as urgent as Needs you, above working", () => {
    const byState = CONVERSATION_SORTS.find((s) => s.id === "state");
    expect(byState?.compare(conv("a", { state: "interrupted" }), conv("w", { state: "working" }))).toBeGreaterThan(0);
    expect(byState?.compare(conv("a", { state: "interrupted" }), conv("n", { state: "needs-you" }))).toBe(0);
  });
  it("is listed with the conversations that need you in the agents menu", () => {
    const groupsOf = agentsGroups({ a: rows[0] ?? null, b: rows[1] ?? null, c: rows[2] ?? null }, "all", null);
    expect(groupsOf.needsYou.map((c) => c.id).sort()).toEqual(["a", "b"]);
  });
  it("waits on its card like Needs you: queues a message, can be stopped, is not compacted", () => {
    expect(sendMode("interrupted")).toBe("queue");
    expect(canStop("interrupted")).toBe(true);
    expect(compactable("interrupted")).toBe(false);
  });
});

describe("the Resume item", () => {
  it("is offered only when the conversation is interrupted", () => {
    expect(conversationOffers({ workspace: "dev", state: "interrupted" }, place).resume).toBe(true);
    for (const state of ["your-turn", "working", "needs-you", "done", "ended"] as const) {
      expect(conversationOffers({ workspace: "dev", state }, place).resume).toBe(false);
    }
  });
  it("leads the header's menu, then runs the resume", () => {
    const resume = vi.fn();
    const entries = headEntries(conversationOffers({ workspace: "dev", state: "interrupted" }, place), { ...act, resume }, "l", "c", noop);
    expect(idsOf(entries).slice(0, 2)).toEqual(["resume", "|"]);
    const item = entries.find((e): e is MenuAction => e !== SEPARATOR && !isSubmenu(e) && e.id === "resume");
    item?.run();
    expect(resume).toHaveBeenCalledOnce();
  });
  it("is absent from the menu of any other state", () => {
    const entries = headEntries(conversationOffers({ workspace: "dev", state: "your-turn" }, place), act, "l", "c", noop);
    expect(idsOf(entries)).not.toContain("resume");
  });
  it("greys what a waiting card forbids: End, Rename, Edit tags, Compact", () => {
    const offers = conversationOffers({ workspace: "dev", state: "interrupted", messageCount: 3 }, place);
    expect(offers.states).toEqual([{ action: "ended", to: "ended", why: "answer it first" }]);
    expect(offers.renameWhy).not.toBeNull();
    expect(offers.tagsWhy).not.toBeNull();
    expect(offers.compactWhy).toBe("answer it first");
    expect(offers.deleteWhy).toBeNull();
  });
});

describe("resumeConversation", () => {
  it("asks conversation.resume for the conversation", async () => {
    const request = vi.spyOn(connection, "request").mockResolvedValue({});
    await resumeConversation("c_1");
    expect(request).toHaveBeenCalledWith("conversation.resume", { conversation: "c_1" });
  });
  it("rejects with the server's refusal", async () => {
    vi.spyOn(connection, "request").mockRejectedValue(new Error("no card"));
    await expect(resumeConversation("c_1")).rejects.toThrow("no card");
  });
});

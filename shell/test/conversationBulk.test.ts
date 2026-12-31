// What the row menu offers for a selection of several, and how a bulk action runs and ends.

import type { ConversationState } from "@bindings/ConversationState";
import { describe, expect, it } from "vitest";
import { btCount } from "../src/state/bulkStrings";
import { bulkOffers, focusAfterRemoval, menuTargets, runEach } from "../src/state/conversationBulk";

const row = (id: string, state: ConversationState, workspace: string | null = "dev") => ({ id, state, workspace });

/** Each state item as `action:ids` with `(why)` when it shows disabled. */
const states = (rows: ReturnType<typeof row>[]) =>
  bulkOffers(rows).states.map((s) => `${s.action}:${s.ids.join(",")}${s.why === null ? "" : ` (${s.why})`}`);

describe("bulkOffers: End N and working folders", () => {
  const folder = { plugin: "git", path: ".papote/work/fix", label: "worktree papote/fix" };
  const withFolder = (id: string, state: ConversationState) => ({ ...row(id, state), workingFolder: folder, ownWorkingFolder: true });

  it("ends plainly a conversation that works in a folder it does not own: it has no end action", () => {
    const shared = { ...row("s", "your-turn"), workingFolder: folder };
    expect(bulkOffers([shared, withFolder("w", "your-turn")]).states.find((s) => s.action === "ended")?.ids).toEqual(["s"]);
  });

  it("skips a conversation with a working folder, which ends from its own menu", () => {
    const offers = bulkOffers([row("a", "your-turn"), withFolder("w", "your-turn"), row("b", "done")]);
    const end = offers.states.find((s) => s.action === "ended");
    expect(end?.ids).toEqual(["a", "b"]);
    expect(end?.why).toBeNull();
    // Mark done still applies to it: only End needs its dialog.
    expect(offers.states.find((s) => s.action === "done")?.ids).toEqual(["a", "w"]);
  });

  it("shows End disabled, saying why, when every selected one has a working folder", () => {
    expect(states([withFolder("a", "your-turn"), withFolder("b", "done")])).toEqual(["done:a", "reopen:b", "ended: (why.ownEnd)"]);
  });

  it("still says to stop first when one runs and the others have folders", () => {
    expect(states([withFolder("a", "your-turn"), row("b", "working")])).toEqual(["done:a", "ended: (why.stop)"]);
  });
});

describe("menuTargets", () => {
  it("acts on the selection when the row is one of two or more", () => {
    expect(menuTargets("b", ["a", "b", "c"])).toEqual(["a", "b", "c"]);
  });
  it("acts on the row alone when it is not selected, or alone selected", () => {
    expect(menuTargets("d", ["a", "b"])).toEqual(["d"]);
    expect(menuTargets("a", ["a"])).toEqual(["a"]);
    expect(menuTargets("a", [])).toEqual(["a"]);
  });
});

describe("bulkOffers: the state items", () => {
  it("applies each item only to those it fits, in the single menu's order", () => {
    const mixed = [row("t", "your-turn"), row("d", "done"), row("e", "ended"), row("w", "working")];
    // Mark done: your turn; Reopen: done and ended; End: your turn and done (not ended, not running).
    expect(states(mixed)).toEqual(["done:t", "reopen:d,e", "ended:t,d"]);
  });

  it("hides an item that fits none and has nothing blocking it", () => {
    expect(states([row("a", "ended"), row("b", "ended")])).toEqual(["reopen:a,b"]);
    expect(states([row("a", "your-turn"), row("b", "your-turn")])).toEqual(["done:a,b", "ended:a,b"]);
  });

  it("shows End disabled with what to do first when every one runs or waits", () => {
    expect(states([row("a", "working"), row("b", "working")])).toEqual(["ended: (why.stop)"]);
    expect(states([row("a", "needs-you"), row("b", "needs-you")])).toEqual(["ended: (why.answer)"]);
    expect(states([row("a", "working"), row("b", "needs-you")])).toEqual(["ended: (why.stopOrAnswer)"]);
    // Interrupted by a restart: its card waits for Resume or Stop.
    expect(states([row("a", "interrupted"), row("b", "interrupted")])).toEqual(["ended: (why.answer)"]);
    expect(states([row("a", "working"), row("b", "interrupted")])).toEqual(["ended: (why.stopOrAnswer)"]);
  });

  it("keeps End enabled when one fits, skipping the running ones", () => {
    expect(states([row("a", "working"), row("b", "done")])).toEqual(["reopen:b", "ended:b"]);
  });
});

describe("bulkOffers: Move and Delete", () => {
  it("hides Move when every one is in a workspace", () => {
    expect(bulkOffers([row("a", "done"), row("b", "done")]).move).toBeNull();
  });

  it("moves only those outside any workspace on your turn or done", () => {
    const move = bulkOffers([row("a", "done", null), row("b", "ended", null), row("c", "your-turn"), row("d", "your-turn", null)]).move;
    expect(move).toEqual({ ids: ["a", "d"], why: null });
  });

  it("shows Move disabled when those outside cannot move now", () => {
    expect(bulkOffers([row("a", "ended", null), row("b", "working", null)]).move).toEqual({ ids: [], why: "why.move" });
  });

  it("deletes all but the running ones; a waiting one can be deleted", () => {
    const offers = bulkOffers([row("a", "working"), row("b", "needs-you"), row("c", "ended")]);
    expect(offers.delete).toEqual({ ids: ["b", "c"], why: null });
    expect(offers.total).toBe(3);
  });

  it("shows Delete disabled when every one runs", () => {
    expect(bulkOffers([row("a", "working"), row("b", "working")]).delete).toEqual({ ids: [], why: "why.stop" });
  });
});

describe("the bulk labels", () => {
  it("say the count in its plural form", () => {
    expect(btCount("delete", 3)).toBe("Delete 3 conversations…");
    expect(btCount("delete", 1)).toBe("Delete 1 conversation…");
    expect(btCount("done", 2)).toBe("Mark 2 conversations done");
  });
});

describe("runEach", () => {
  it("calls every id at once and keeps going past a failure", async () => {
    const started: string[] = [];
    const result = await runEach(["a", "b", "c"], (id) => {
      started.push(id);
      return id === "b" ? Promise.reject(new Error("refused")) : Promise.resolve(id.toUpperCase());
    });
    expect(started).toEqual(["a", "b", "c"]);
    expect(result.done).toEqual([{ id: "a", value: "A" }, { id: "c", value: "C" }]);
    expect(result.failed.map((f) => f.id)).toEqual(["b"]);
  });

  it("starts them all before any answers", async () => {
    let inFlight = 0;
    let most = 0;
    await runEach(["a", "b", "c"], async () => {
      inFlight += 1;
      most = Math.max(most, inFlight);
      await Promise.resolve();
      inFlight -= 1;
    });
    expect(most).toBe(3);
  });
});

describe("focusAfterRemoval", () => {
  const keys = ["a", "b", "c", "d", "e"];
  it("keeps focus on the row when it stays", () => {
    expect(focusAfterRemoval(keys, new Set(["b"]), "c")).toBe("c");
  });
  it("goes to the first row left after it", () => {
    expect(focusAfterRemoval(keys, new Set(["b", "c", "d"]), "c")).toBe("e");
  });
  it("goes to the last row left before it at the end of the list", () => {
    expect(focusAfterRemoval(keys, new Set(["d", "e"]), "e")).toBe("c");
  });
  it("finds none when all left or the row is not listed", () => {
    expect(focusAfterRemoval(["a"], new Set(["a"]), "a")).toBeNull();
    expect(focusAfterRemoval(keys, new Set(), "z")).toBeNull();
  });
});

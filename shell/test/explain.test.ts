// @vitest-environment jsdom
// Explain: the card and tool-call text sent to the server, its cuts, and the cache of answers.
// (jsdom: state/explain.ts imports the client and investigate, which read the page on load.)

import type { Card } from "@bindings/Card";
import { describe, expect, it, vi } from "vitest";
import type { ToolResult } from "../src/state/command";
import { CACHE_MAX, CARD_MAX, RESULT_MAX, buildCardText, buildToolCallText, cardKey, createExplainCache, fit, toolCallKey } from "../src/state/explain";

function card(partial: Record<string, unknown>): Card {
  return {
    id: "k_1",
    conversationId: "c_1",
    owner: "papote",
    toolCallId: null,
    turnId: "r_1",
    createdAt: 0,
    settledAt: null,
    fallback: "",
    status: "pending",
    outcome: null,
    ...partial,
  } as unknown as Card;
}

const result = (over: Partial<ToolResult>): ToolResult => ({ type: "toolResult", toolCallId: "t_1", content: "ok", isError: false, ...over });

describe("buildCardText", () => {
  it("tells a question's header, text, mode and each option with its description", () => {
    const text = buildCardText(card({
      kind: "question",
      data: { questions: [{ header: "Style", question: "Which style?", multiSelect: true, options: [{ label: "Tabs", description: "Use tabs." }, { label: "Spaces", description: "Use\nspaces.", preview: "```x```" }] }] },
    }));
    expect(text).toContain("`question`");
    expect(text).toContain("Status: pending");
    expect(text).toContain("### Style");
    expect(text).toContain("Question: Which style?");
    expect(text).toContain("several choices allowed");
    expect(text).toContain("Option `Tabs`: Use tabs.");
    expect(text).toContain("Option `Spaces`: Use spaces.");
    expect(text).toContain("````markdown");
  });

  it("turns a multi-line header into one line", () => {
    const text = buildCardText(card({
      kind: "question",
      data: { questions: [{ header: "a \n\n b", question: "Q?", multiSelect: false, options: [] }] },
    }));
    expect(text).toContain("### a b");
  });

  it("tells a confirmation's action, why, tool, warnings, choices and details", () => {
    const text = buildCardText(card({
      kind: "confirmation",
      data: {
        source: "plugin", action: "Delete the branch", details: "Branch `old`", why: "hard-to-undo", tool: "git.delete", firstUse: true,
        plugin: { id: "git", name: "Git" }, target: "repo", warnings: ["It is gone"], typeToConfirm: "old",
        choices: [{ id: "a", title: "Delete", danger: true }, { id: "b", title: "Keep" }],
      },
    }));
    expect(text).toContain("Action: Delete the branch");
    expect(text).toContain("Why it asks: hard-to-undo");
    expect(text).toContain("Held tool: `git.delete`");
    expect(text).toContain("Git (`git`)");
    expect(text).toContain("- It is gone");
    expect(text).toContain("- `Delete` (danger)");
    expect(text).toContain("- `Keep`");
    expect(text).toContain("First use of this tool");
    expect(text).toContain("must type a phrase");
    expect(text).toContain("Branch `old`");
  });

  it("says the answer once given", () => {
    const text = buildCardText(card({ kind: "confirmation", status: "answered", outcome: { decision: "confirmed" }, data: { source: "agent", action: "A", details: "", why: "grants-reach" } }));
    expect(text).toContain("Status: answered");
    expect(text).toContain("Answer given");
    expect(text).toContain("confirmed");
  });

  it("gives another kind its fallback and its data", () => {
    const text = buildCardText(card({ kind: "notification", fallback: "Build done", data: { title: "Build" } }));
    expect(text).toContain("Build done");
    expect(text).toContain('"title": "Build"');
  });

  it("treats a plugin card that bears a core kind's name as its own", () => {
    const text = buildCardText(card({ owner: "dice", kind: "question", fallback: "Roll?", data: { n: 6 } }));
    expect(text).toContain("`dice`");
    expect(text).toContain("Roll?");
    expect(text).toContain('"n": 6');
  });

  it("never sends a secret card's data", () => {
    const text = buildCardText(card({ kind: "secret", fallback: "A secret is asked", data: { name: "TOKEN", value: "hunter2" } }));
    expect(text).toContain("A secret is asked");
    expect(text).not.toContain("hunter2");
  });

  it("cuts a huge card to the limit", () => {
    const text = buildCardText(card({ kind: "confirmation", data: { source: "agent", action: "A", details: "x".repeat(50_000), why: "hard-to-undo" } }));
    expect(text.length).toBeLessThanOrEqual(CARD_MAX);
    expect(text).toContain("more characters cut");
  });
});

describe("buildToolCallText", () => {
  it("tells the tool, its plugin, its arguments and a result", () => {
    const text = buildToolCallText("git.status", { path: "src" }, result({ content: "clean" }));
    expect(text).toContain("`git.status`");
    expect(text).toContain("Plugin: `git`");
    expect(text).toContain('"path": "src"');
    expect(text).toContain("The call succeeded.");
    expect(text).toContain("clean");
  });

  it("says a call failed", () => {
    const text = buildToolCallText("files.read", { path: "x" }, result({ content: "no such file", isError: true }));
    expect(text).toContain("The call failed.");
    expect(text).toContain("no such file");
  });

  it("says a call has no result yet, and leaves out the plugin of an undotted tool", () => {
    const text = buildToolCallText("shell", undefined, undefined);
    expect(text).toContain("no result yet");
    expect(text).not.toContain("Plugin:");
    expect(text).not.toContain("Arguments");
  });

  it("cuts a long result, and the whole to the limit", () => {
    const text = buildToolCallText("a.b", {}, result({ content: "y".repeat(RESULT_MAX * 3) }));
    expect(text).toContain("more characters cut");
    expect(text.length).toBeLessThan(RESULT_MAX + 500);
    expect(fit("z".repeat(CARD_MAX + 5), CARD_MAX).length).toBeLessThanOrEqual(CARD_MAX);
  });
});

describe("keys", () => {
  it("tell a card from a call", () => {
    expect(cardKey({ id: "k_1" })).toBe("card:k_1");
    expect(toolCallKey("t_1")).toBe("tool:t_1");
  });
});

/** A request the test settles by hand. */
function deferred() {
  let resolve!: (v: string) => void;
  let reject!: (e: unknown) => void;
  const promise = new Promise<string>((res, rej) => { resolve = res; reject = rej; });
  return { promise, resolve, reject };
}

describe("createExplainCache", () => {
  it("makes one call for two clicks, and keeps the answer", async () => {
    const d = deferred();
    const ask = vi.fn(() => d.promise);
    const cache = createExplainCache(ask);
    const first = cache.explain("c_1", "card:1", () => "text");
    const second = cache.explain("c_1", "card:1", () => "text");
    expect(cache.get("c_1", "card:1")).toEqual({ state: "loading" });
    d.resolve("Plain words");
    await Promise.all([first, second]);
    expect(ask).toHaveBeenCalledTimes(1);
    expect(ask).toHaveBeenCalledWith("c_1", "text");
    expect(cache.get("c_1", "card:1")).toEqual({ state: "done", text: "Plain words" });
    await cache.explain("c_1", "card:1", () => "text");
    expect(ask).toHaveBeenCalledTimes(1);
  });

  it("keeps a failure, then retries it with a new call", async () => {
    const ask = vi.fn<(c: string, t: string) => Promise<string>>()
      .mockRejectedValueOnce(new Error("model down"))
      .mockResolvedValueOnce("Now fine");
    const cache = createExplainCache(ask);
    await cache.explain("c_1", "k", () => "t");
    const failed = cache.get("c_1", "k");
    expect(failed?.state).toBe("failed");
    expect(failed?.state === "failed" ? failed.message : "").toContain("model down");
    const retry = cache.retry("c_1", "k", () => "t");
    expect(cache.get("c_1", "k")).toEqual({ state: "loading" });
    await retry;
    expect(ask).toHaveBeenCalledTimes(2);
    expect(cache.get("c_1", "k")).toEqual({ state: "done", text: "Now fine" });
  });

  it("does nothing on a retry of an entry that is not failed", async () => {
    const ask = vi.fn(() => Promise.resolve("ok"));
    const cache = createExplainCache(ask);
    await cache.retry("c_1", "none", () => "t");
    expect(ask).not.toHaveBeenCalled();
    await cache.explain("c_1", "k", () => "t");
    await cache.retry("c_1", "k", () => "t");
    expect(ask).toHaveBeenCalledTimes(1);
  });

  it("keeps a conversation's entries apart, and builds the text only when asking", async () => {
    const ask = vi.fn((c: string) => Promise.resolve(`for ${c}`));
    const cache = createExplainCache(ask);
    const text = vi.fn(() => "t");
    await cache.explain("c_1", "k", text);
    await cache.explain("c_1", "k", text);
    await cache.explain("c_2", "k", text);
    expect(text).toHaveBeenCalledTimes(2);
    expect(cache.get("c_2", "k")).toEqual({ state: "done", text: "for c_2" });
  });

  it("fails as an entry when the text cannot be built", async () => {
    const cache = createExplainCache(() => Promise.resolve("never"));
    await cache.explain("c_1", "k", () => { throw new Error("bad card"); });
    expect(cache.get("c_1", "k")?.state).toBe("failed");
  });

  it("tells its listeners of each change until they stop", async () => {
    const cache = createExplainCache(() => Promise.resolve("ok"));
    const heard = vi.fn();
    const stop = cache.subscribe(heard);
    await cache.explain("c_1", "k", () => "t");
    expect(heard).toHaveBeenCalledTimes(2);
    stop();
    await cache.explain("c_1", "other", () => "t");
    expect(heard).toHaveBeenCalledTimes(2);
  });

  it("drops the oldest entries past its bound, never one that loads", async () => {
    expect(CACHE_MAX).toBe(200);
    const d = deferred();
    const cache = createExplainCache((_c, t) => (t === "slow" ? d.promise : Promise.resolve(t)), 3);
    const slow = cache.explain("c", "slow", () => "slow");
    for (const k of ["a", "b", "c", "d"]) await cache.explain("c", k, () => k);
    expect(cache.get("c", "slow")).toEqual({ state: "loading" });
    expect(cache.get("c", "a")).toBeUndefined();
    expect(cache.get("c", "d")).toEqual({ state: "done", text: "d" });
    d.resolve("late");
    await slow;
    expect(cache.get("c", "slow")).toEqual({ state: "done", text: "late" });
  });
});

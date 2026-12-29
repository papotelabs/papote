// What a finished tool call's row shows (state/toolSteps.ts): its input and result cut to a readable
// length, a failure's reason in one line, the calls whose card was declined, a `papote.confirm` the
// approval level let through, and the tool's name in words (state/format.ts toolWords).

import type { Card } from "@bindings/Card";
import { describe, expect, it } from "vitest";
import type { ToolResult } from "../src/state/command";
import { toolWords } from "../src/state/format";
import { CAP_CHARS, CAP_LINES, capText, declinedCalls, failureReason, inputText, wentAheadAction } from "../src/state/toolSteps";

const result = (content: string, isError = false): ToolResult => ({ type: "toolResult", toolCallId: "call_1", content, isError });

describe("toolWords", () => {
  it("names the plugin, first letter up, and the tool in words", () => {
    expect(toolWords("files.read")).toBe("Files · read");
    expect(toolWords("papote__request_permission")).toBe("Papote · request permission");
    expect(toolWords("my-plugin.roll_dice")).toBe("My plugin · roll dice");
  });
  it("names the owner as the workspace knows it, Papote for the core, the id's rule when unknown", () => {
    const names: Record<string, string> = { typescript: "TypeScript", "my-plugin": "Dice roller", papote: "Not this", gh: "  " };
    const nameOf = (owner: string) => names[owner];
    expect(toolWords("typescript.definition", nameOf)).toBe("TypeScript · definition");
    expect(toolWords("my-plugin.roll_dice", nameOf)).toBe("Dice roller · roll dice");
    expect(toolWords("papote__ask", nameOf)).toBe("Papote · ask");
    expect(toolWords("gh.create_issue", nameOf)).toBe("Gh · create issue");
    expect(toolWords("other_one.x", nameOf)).toBe("Other one · x");
  });
  it("keeps a name without a plugin part as it is", () => {
    expect(toolWords("search")).toBe("search");
    expect(toolWords(".x")).toBe(".x");
    expect(toolWords("x.")).toBe("x.");
  });
});

describe("capText", () => {
  it("keeps a short text whole", () => {
    expect(capText("abc")).toEqual({ head: "abc", cut: false, total: 3 });
  });
  it("cuts at the character cap", () => {
    const c = capText("x".repeat(CAP_CHARS + 10));
    expect(c.head).toHaveLength(CAP_CHARS);
    expect(c.cut).toBe(true);
    expect(c.total).toBe(CAP_CHARS + 10);
  });
  it("cuts at the line cap first when the lines are short", () => {
    const text = Array.from({ length: CAP_LINES + 5 }, (_, i) => `line ${i}`).join("\n");
    const c = capText(text);
    expect(c.head.split("\n")).toHaveLength(CAP_LINES);
    expect(c.cut).toBe(true);
  });
  it("never cuts inside a surrogate pair", () => {
    const c = capText(`ab😀cd`, 3);
    expect(c.head).toBe("ab");
  });
});

describe("inputText", () => {
  it("indents an object, keeps a string, and has nothing for no input", () => {
    expect(inputText({ path: "a.txt" })).toBe('{\n  "path": "a.txt"\n}');
    expect(inputText("raw")).toBe("raw");
    expect(inputText(undefined)).toBe("");
    expect(inputText(null)).toBe("");
    expect(inputText({})).toBe("");
    expect(inputText([1])).toBe("[\n  1\n]");
  });
  it("has nothing for a value JSON cannot write", () => {
    const loop: Record<string, unknown> = {};
    loop.self = loop;
    expect(inputText(loop)).toBe("");
    expect(inputText(() => 1)).toBe("");
  });
});

describe("failureReason", () => {
  it("is the first line with words of a failure, cut", () => {
    expect(failureReason(result("\n  unknown tool: files.read\nmore", true))).toBe("unknown tool: files.read");
    const long = failureReason(result("y".repeat(300), true)) ?? "";
    expect(long.endsWith("…")).toBe(true);
    expect(long.length).toBeLessThanOrEqual(120);
  });
  it("is null on a success, a blank failure or no result", () => {
    expect(failureReason(result("fine"))).toBeNull();
    expect(failureReason(result("  \n ", true))).toBeNull();
    expect(failureReason(undefined)).toBeNull();
  });
});

describe("wentAheadAction", () => {
  const notAsked = result("Confirmed. (Not asked: this conversation's approval level does not ask for this.)");
  it("names the action of a papote.confirm the approval level let through", () => {
    expect(wentAheadAction("papote.confirm", { action: " Delete the build folder " }, notAsked)).toBe("Delete the build folder");
    expect(wentAheadAction("papote__confirm", { action: "Push" }, notAsked)).toBe("Push");
  });
  it("is null for a card that was asked, a failure, another tool or no action", () => {
    expect(wentAheadAction("papote.confirm", { action: "Push" }, result("Confirmed."))).toBeNull();
    expect(wentAheadAction("papote.confirm", { action: "Push" }, result("Confirmed. (Not asked", true))).toBeNull();
    expect(wentAheadAction("files.read", { action: "Push" }, notAsked)).toBeNull();
    expect(wentAheadAction("papote.confirm", {}, notAsked)).toBeNull();
    expect(wentAheadAction("papote.confirm", null, notAsked)).toBeNull();
    expect(wentAheadAction("papote.confirm", { action: "Push" }, undefined)).toBeNull();
  });
});

describe("declinedCalls", () => {
  const card = (over: Record<string, unknown>): Card => ({ kind: "question", toolCallId: "call_1", status: "answered", outcome: null, ...over }) as unknown as Card;
  it("holds the calls whose card was declined, by status or by outcome", () => {
    const set = declinedCalls([
      card({ toolCallId: "a", status: "declined" }),
      card({ toolCallId: "b", kind: "confirmation", outcome: { decision: "declined", reason: null } }),
      card({ toolCallId: "c", kind: "confirmation", outcome: { decision: "confirmed", reason: null } }),
      card({ toolCallId: "d" }),
    ]);
    expect([...set]).toEqual(["a", "b"]);
  });
  it("leaves out a card the core raised, a notification, and a missing record", () => {
    const set = declinedCalls([card({ toolCallId: null, status: "declined" }), card({ kind: "notification", status: "declined" }), null, undefined]);
    expect(set.size).toBe(0);
  });
});

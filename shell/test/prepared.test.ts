// What the shell does to a prepared conversation's text (state/prepared.ts): the facts as text cut
// to their limits before they go to the core, the rendered prompt cut at 10,000, the facts a
// template's `uses` names that a place lacks, and a conversation's preset title.

import type { Conversation } from "@bindings/Conversation";
import { describe, expect, it } from "vitest";
import {
  MAX_FACT_CHARS,
  MAX_PROMPT_CHARS,
  MAX_SELECTION_CHARS,
  cutFact,
  cutLine,
  cutPrompt,
  factText,
  factsLacking,
  factsToSend,
  presetTitleOf,
} from "../src/state/prepared";

describe("factsToSend", () => {
  it("sends each fact as text: numbers and booleans printed, objects as JSON, absent ones left out", () => {
    expect(factsToSend({ path: "src/a.rs", from: 3, dirty: false, o: { a: 1 }, gone: null, none: undefined }))
      .toEqual({ path: "src/a.rs", from: "3", dirty: "false", o: '{"a":1}' });
  });

  it("cuts a fact past 2,000 characters with an ellipsis, the selection past 4,000 with a line saying how much", () => {
    const sent = factsToSend({ name: "x".repeat(MAX_FACT_CHARS + 5), selection: "y".repeat(MAX_SELECTION_CHARS + 1234) });
    expect(sent.name).toBe(`${"x".repeat(MAX_FACT_CHARS)}…`);
    expect(sent.selection).toBe(`${"y".repeat(MAX_SELECTION_CHARS)}\n${cutLine(1234)}`);
    expect(cutLine(1234)).toMatch(/^\(cut: 1.?234 more characters\)$/);
  });

  it("keeps a selection at the limit whole, and never splits a surrogate pair", () => {
    const s = "z".repeat(MAX_SELECTION_CHARS);
    expect(cutFact("selection", s)).toBe(s);
    const out = cutFact("name", "😀".repeat(MAX_FACT_CHARS + 1));
    expect(Array.from(out)).toHaveLength(MAX_FACT_CHARS + 1);
    expect(out.endsWith("😀…")).toBe(true);
  });
});

describe("cutPrompt", () => {
  it("cuts the prompt to 10,000 characters, the cut line included", () => {
    const r = cutPrompt("w".repeat(6 * MAX_FACT_CHARS));
    expect(r.cut).toBe(true);
    expect(Array.from(r.prompt).length).toBeLessThanOrEqual(MAX_PROMPT_CHARS);
    const kept = r.prompt.indexOf("\n\n");
    expect(r.prompt.slice(kept + 2)).toBe(cutLine(6 * MAX_FACT_CHARS - kept));
  });

  it("does not mark a prompt within the limit as cut", () => {
    expect(cutPrompt("hello dev")).toEqual({ prompt: "hello dev", cut: false });
  });
});

describe("factsLacking", () => {
  it("lists the facts named that the place lacks, null counting as lacking; workspace and plugin always given", () => {
    expect(factsLacking(["lines", "link", "path", "plugin", "workspace"], { path: "x", lines: null })).toEqual(["lines", "link"]);
    expect(factsLacking(["path"], { path: "" })).toEqual([]);
  });
});

describe("factText", () => {
  it("writes objects as JSON and absent values as undefined", () => {
    expect(factText({ a: 1 })).toBe('{"a":1}');
    expect(factText(undefined)).toBeUndefined();
    expect(factText(null)).toBeUndefined();
    expect(factText(10n)).toBe("10");
  });
});

describe("presetTitleOf", () => {
  it("is the title kept on the conversation, none when blank or absent", () => {
    const c = (presetTitle?: string) => ({ id: "c", ...(presetTitle === undefined ? {} : { presetTitle }) }) as unknown as Conversation;
    expect(presetTitleOf(c("Review ticket"))).toBe("Review ticket");
    expect(presetTitleOf(c("  "))).toBeUndefined();
    expect(presetTitleOf(c())).toBeUndefined();
  });
});

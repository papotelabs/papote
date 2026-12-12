import { describe, expect, it } from "vitest";
import {
  MAX_FACT_CHARS,
  MAX_PROMPT_CHARS,
  MAX_SELECTION_CHARS,
  cutLine,
  expandPrompt,
  factText,
  missingFacts,
  placeholdersOf,
} from "../src/state/prepared";

function expanded(template: string, facts: Record<string, unknown>): string {
  const r = expandPrompt(template, facts);
  if (!r.ok) throw new Error(`not expanded: ${JSON.stringify(r)}`);
  return r.prompt;
}

describe("placeholdersOf", () => {
  it("lists each name once, in order, and skips literal braces", () => {
    expect(placeholdersOf("{a} {{x}} {b-1} {a} {c_d}")).toEqual(["a", "b-1", "c_d"]);
  });

  it("answers null for a malformed brace", () => {
    for (const t of ["{", "a }", "{A}", "{}", "{a b}", "{a{b}"]) expect(placeholdersOf(t)).toBeNull();
  });
});

describe("expandPrompt", () => {
  it("replaces placeholders from the facts and writes literal braces", () => {
    expect(expanded("Explain {path} ({lines}): {{not}} a fact}}", { path: "src/a.rs", lines: "16-17" }))
      .toBe("Explain src/a.rs (16-17): {not} a fact}");
  });

  it("prints numbers and booleans", () => {
    expect(expanded("{from}-{to} {dirty}", { from: 3, to: 9, dirty: false })).toBe("3-9 false");
  });

  it("expands once: a fact holding braces is printed as is", () => {
    expect(expanded("{a}", { a: "{b} {{", b: "no" })).toBe("{b} {{");
  });

  it("stops on a missing fact, null counting as missing", () => {
    expect(expandPrompt("{path} {lines} {link}", { path: "x", lines: null })).toEqual({
      ok: false,
      reason: "missing",
      missing: ["lines", "link"],
    });
    expect(missingFacts("{path}", { path: "" })).toEqual([]);
  });

  it("refuses a malformed template rather than start a partial prompt", () => {
    expect(expandPrompt("oops }", {})).toEqual({ ok: false, reason: "malformed" });
  });

  it("cuts a fact past 2,000 characters with an ellipsis", () => {
    const out = expanded("[{name}]", { name: "x".repeat(MAX_FACT_CHARS + 5) });
    expect(out).toBe(`[${"x".repeat(MAX_FACT_CHARS)}…]`);
  });

  it("cuts the selection past 4,000 with a final line saying how much", () => {
    const out = expanded("{selection}", { selection: "y".repeat(MAX_SELECTION_CHARS + 1234) });
    expect(out).toBe(`${"y".repeat(MAX_SELECTION_CHARS)}\n${cutLine(1234)}`);
    expect(cutLine(1234)).toMatch(/^\(cut: 1.?234 more characters\)$/);
  });

  it("keeps a selection at the limit whole", () => {
    const s = "z".repeat(MAX_SELECTION_CHARS);
    expect(expanded("{selection}", { selection: s })).toBe(s);
  });

  it("counts code points, never splitting a surrogate pair", () => {
    const out = expanded("{name}", { name: "😀".repeat(MAX_FACT_CHARS + 1) });
    expect(Array.from(out)).toHaveLength(MAX_FACT_CHARS + 1);
    expect(out.endsWith("😀…")).toBe(true);
  });

  it("cuts the whole prompt to 10,000 characters, the cut line included", () => {
    const facts: Record<string, string> = {};
    const names = ["a", "b", "c", "d", "e", "f"];
    for (const n of names) facts[n] = "w".repeat(MAX_FACT_CHARS);
    const r = expandPrompt(names.map((n) => `{${n}}`).join(""), facts);
    expect(r.ok && r.cut).toBe(true);
    if (!r.ok) return;
    expect(Array.from(r.prompt).length).toBeLessThanOrEqual(MAX_PROMPT_CHARS);
    const kept = r.prompt.indexOf("\n\n");
    expect(r.prompt.slice(kept + 2)).toBe(cutLine(6 * MAX_FACT_CHARS - kept));
  });

  it("does not mark a prompt within the limit as cut", () => {
    expect(expandPrompt("hello {workspace}", { workspace: "dev" })).toEqual({ ok: true, prompt: "hello dev", cut: false });
  });
});

describe("factText", () => {
  it("writes objects as JSON and absent values as undefined", () => {
    expect(factText({ a: 1 })).toBe('{"a":1}');
    expect(factText(undefined)).toBeUndefined();
    expect(factText(null)).toBeUndefined();
  });
});

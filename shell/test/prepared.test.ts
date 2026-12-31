import { describe, expect, it } from "vitest";
import { MAX_PROMPT_CHARS, factText, wireFacts } from "../src/state/prepared";

describe("factText", () => {
  it("writes objects as JSON and absent values as undefined", () => {
    expect(factText({ a: 1 })).toBe('{"a":1}');
    expect(factText(undefined)).toBeUndefined();
    expect(factText(null)).toBeUndefined();
  });

  it("prints strings, numbers and booleans as they are", () => {
    expect(factText("a")).toBe("a");
    expect(factText(3)).toBe("3");
    expect(factText(false)).toBe("false");
    expect(factText(10n)).toBe("10");
  });
});

describe("wireFacts", () => {
  it("keeps each present fact as text and drops the absent ones", () => {
    expect(wireFacts({ path: "src/a.rs", from: 3, dirty: false, lines: null, none: undefined })).toEqual({
      path: "src/a.rs",
      from: "3",
      dirty: "false",
    });
  });

  it("keeps a fact named `__proto__` as an own fact, not as the prototype", () => {
    const facts = wireFacts(JSON.parse('{"__proto__":"x","constructor":"y"}') as Record<string, unknown>);
    expect(Object.hasOwn(facts, "__proto__")).toBe(true);
    expect(facts.constructor).toBe("y");
  });
});

describe("MAX_PROMPT_CHARS", () => {
  it("is the core's cap", () => {
    expect(MAX_PROMPT_CHARS).toBe(10_000);
  });
});

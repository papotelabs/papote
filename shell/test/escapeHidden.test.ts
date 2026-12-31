// escapeHidden (one-line values) and escapeHiddenText (multi-line text) in state/escapeHidden.ts.

import { describe, expect, it } from "vitest";
import { escapeHidden, escapeHiddenText } from "../src/state/escapeHidden";

describe("escapeHiddenText", () => {
  it("keeps line breaks and tabs", () => {
    expect(escapeHiddenText("a\nb\tc\n\nd")).toBe("a\nb\tc\n\nd");
  });

  it("escapes a carriage return, even next to a kept line break", () => {
    expect(escapeHiddenText("a\r\nb")).toBe("a\\u{000D}\nb");
  });

  it.each([
    ["\u001B", "\\u{001B}"],
    ["\u202E", "\\u{202E}"],
    ["\u200B", "\\u{200B}"],
    ["\uFEFF", "\\u{FEFF}"],
  ])("escapes %j", (hidden, escaped) => {
    expect(escapeHiddenText(`x${hidden}y\nz`)).toBe(`x${escaped}y\nz`);
  });

  it("leaves visible text, Unicode included, as it is", () => {
    expect(escapeHiddenText("héllo 日本 😀")).toBe("héllo 日本 😀");
    expect(escapeHiddenText("")).toBe("");
  });
});

describe("escapeHidden", () => {
  it("still escapes a line break and a tab", () => {
    expect(escapeHidden("a\nb")).toBe("a\\u{000A}b");
    expect(escapeHidden("a\tb")).toBe("a\\u{0009}b");
  });
});

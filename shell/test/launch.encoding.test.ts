// api/launch.ts was once reported as invalid UTF-8 (a replacement character in a comment, an
// ellipsis written as raw bytes next to CRLF line ends). Its source is plain ASCII now, the
// characters it needs written as \u escapes; this keeps it so.

import { describe, expect, it } from "vitest";
import source from "../src/api/launch.ts?raw";
import { launchFailureText } from "../src/api/launch";

describe("api/launch.ts as a file", () => {
  it("is plain ASCII: no replacement character, no raw multi-byte character", () => {
    expect(source.length).toBeGreaterThan(1000);
    expect(source.split(String()).filter((c) => (c.codePointAt(0) ?? 0) > 0x7f)).toEqual([]);
  });

  it("ends its lines one way", () => {
    expect(source.includes(String.fromCharCode(13))).toBe(false);
  });

  it("still ends a cut reason with the ellipsis the banner shows", () => {
    const ellipsis = String.fromCodePoint(0x2026);
    expect(launchFailureText("x".repeat(1000)).endsWith(ellipsis)).toBe(true);
    expect(launchFailureText(`done${ellipsis}`)).toBe(`done${ellipsis}`);
    expect(launchFailureText("a\u007fb\u0007c")).toBe("a b c.");
  });
});

import { describe, expect, it } from "vitest";
import { COPY_TEXT_MAX } from "@papote/plugin";
import { copyShown, copyTextOf, copyWithGrant, mayCopy } from "../src/ui/lib/copy/copyModel";

const GRANT = ["clipboard.write"];

describe("copyModel", () => {
  it("allows a copy only with the clipboard.write grant", () => {
    expect(mayCopy(GRANT)).toBe(true);
    expect(mayCopy(["capture.window"])).toBe(false);
    expect(mayCopy(undefined)).toBe(false);
  });

  it("cuts the text to its limit and reads a non-string as empty", () => {
    expect(copyTextOf("abc")).toBe("abc");
    expect(copyTextOf("x".repeat(COPY_TEXT_MAX + 5))).toHaveLength(COPY_TEXT_MAX);
    expect(copyTextOf(42)).toBe("");
    expect(copyTextOf(undefined)).toBe("");
  });

  it("writes the text when granted", async () => {
    const written: string[] = [];
    const clipboard = { writeText: (t: string) => { written.push(t); return Promise.resolve(); } };
    expect(await copyWithGrant(GRANT, "1234", clipboard)).toBeNull();
    expect(written).toEqual(["1234"]);
  });

  it("refuses without the grant and does not touch the clipboard", async () => {
    const written: string[] = [];
    const clipboard = { writeText: (t: string) => { written.push(t); return Promise.resolve(); } };
    const failure = await copyWithGrant([], "x", clipboard);
    expect(failure?.code).toBe("no-permission");
    expect(written).toEqual([]);
  });

  it("says clipboard-failed when the browser refuses or has no clipboard", async () => {
    const refusing = { writeText: () => Promise.reject(new Error("denied")) };
    expect((await copyWithGrant(GRANT, "x", refusing))?.code).toBe("clipboard-failed");
    expect((await copyWithGrant(GRANT, "x", undefined))?.code).toBe("clipboard-failed");
  });

  it("writes a text the shell shows without a grant, and says clipboard-failed when refused", async () => {
    const written: string[] = [];
    const clipboard = { writeText: (t: string) => { written.push(t); return Promise.resolve(); } };
    expect(await copyShown("  a\n\tb\n", clipboard)).toBeNull();
    expect(written).toEqual(["  a\n\tb\n"]);
    expect((await copyShown("x", { writeText: () => Promise.reject(new Error("denied")) }))?.code).toBe("clipboard-failed");
    expect((await copyShown("x", undefined))?.code).toBe("clipboard-failed");
  });
});

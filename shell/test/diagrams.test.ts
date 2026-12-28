// A fenced block drawn as a picture by a plugin (state/diagram.ts): a drawing that fails comes
// back as a reason, never a throw, so the block keeps its source. The Salt parser moved to the
// Diagrams plugin (plugins/diagrams/test/parser.test.ts); the pictures are checked in the app.

import { describe, expect, it } from "vitest";
import { drawSafely, drawingError } from "../src/state/diagram";

describe("a drawing that fails", () => {
  it("answers the drawing when it works", async () => {
    await expect(drawSafely(() => Promise.resolve("svg"))).resolves.toEqual({ ok: true, value: "svg" });
  });

  it("answers the reason, never throws, when loading or drawing fails", async () => {
    await expect(drawSafely(() => Promise.reject(new Error("Parse error on line 2:\n...")))).resolves.toEqual({
      ok: false,
      message: "Parse error on line 2: ...",
    });
    await expect(drawSafely(() => { throw new Error("Failed to fetch dynamically imported module"); })).resolves.toMatchObject({ ok: false });
    // eslint-disable-next-line @typescript-eslint/prefer-promise-reject-errors -- a library may reject with anything
    await expect(drawSafely(() => Promise.reject(42))).resolves.toEqual({ ok: false, message: "the drawing failed." });
  });

  it("tells the failure as its caller words it, when given how", async () => {
    const worded = (error: unknown) => ({ reason: error instanceof RangeError ? "too large" : "failed", detail: drawingError(error) });
    await expect(drawSafely(() => Promise.reject(new RangeError("9000 nodes")), worded)).resolves.toEqual({ ok: false, reason: "too large", detail: "9000 nodes" });
    await expect(drawSafely(() => Promise.resolve(1), worded)).resolves.toEqual({ ok: true, value: 1 });
  });

  it("keeps the reason to one short line", () => {
    expect(drawingError(new Error("x".repeat(1000)))).toHaveLength(300);
    expect(drawingError("  a\n\n b ")).toBe("a b");
  });
});

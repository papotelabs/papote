// The `folded` field of a review's rows (shared/review.ts): read as the backend sends it, and a
// malformed one is dropped without refusing the row or the review.

import { describe, expect, it } from "vitest";
import { asReview } from "../shared/review.ts";

const row = (extra: Record<string, unknown>) => ({ path: "Cargo.lock", letter: "A", review: "unreviewed", id: "x", ...extra });

const review = (files: unknown[]) =>
  asReview({ state: "ok", key: "k", base: { ref: "main" }, head: { ref: "f" }, files, counts: { unreviewed: files.length, reviewed: 0, modified: 0 }, total: files.length, truncated: false });

function rows(files: unknown[]) {
  const r = review(files);
  if (r === null || r.state !== "ok") throw new Error("not a review");
  return r.files;
}

describe("a review row's folded field", () => {
  it("keeps each reason, with its pattern for a pattern", () => {
    const [a, b, c] = rows([row({ folded: { reason: "pattern", pattern: "**/Cargo.lock" } }), row({ folded: { reason: "rename" } }), row({ folded: { reason: "large" } })]);
    expect(a?.folded).toEqual({ reason: "pattern", pattern: "**/Cargo.lock" });
    expect(b?.folded).toEqual({ reason: "rename" });
    expect(c?.folded).toEqual({ reason: "large" });
  });

  it("leaves a row with no folded, or a malformed one, unfolded", () => {
    const list = rows([row({}), row({ folded: { reason: "other" } }), row({ folded: "pattern" }), row({ folded: null }), row({ folded: { pattern: "x" } })]);
    expect(list).toHaveLength(5);
    for (const r of list) expect(r.folded).toBeUndefined();
  });

  it("drops a pattern that is not text", () => {
    expect(rows([row({ folded: { reason: "pattern", pattern: 3 } })])[0]?.folded).toEqual({ reason: "pattern" });
  });
});

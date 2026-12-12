// Which workspace draws a document's fences (ui/lib/diagrams/fenceWorkspace.ts): the place the
// Markdown is drawn in first, the address otherwise.

import { describe, expect, it } from "vitest";
import { fenceSlug } from "../src/ui/lib/diagrams/fenceWorkspace";

describe("fenceSlug", () => {
  it("takes the provided workspace over the address's", () => {
    expect(fenceSlug("a", "b")).toBe("a");
    expect(fenceSlug("a", null)).toBe("a");
  });

  it("keeps a provided null: a place outside any workspace", () => {
    expect(fenceSlug(null, "b")).toBeNull();
  });

  it("falls back to the address when nothing is provided", () => {
    expect(fenceSlug(undefined, "b")).toBe("b");
    expect(fenceSlug(undefined, null)).toBeNull();
  });
});

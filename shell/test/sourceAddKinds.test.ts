// The kinds Add a source offers: every kind with Remote marketplace on, the two read from this
// computer with it off (state/sourceAdd.ts).

import { describe, expect, it } from "vitest";
import { ADD_KINDS, addKindsFor, firstAddKind } from "../src/state/sourceAdd";

describe("addKindsFor", () => {
  it("offers every kind with Remote marketplace on", () => {
    expect(addKindsFor(true)).toEqual(ADD_KINDS);
    expect(firstAddKind(true)).toBe("company-copy");
  });
  it("offers the local folder and the offline export with it off", () => {
    expect(addKindsFor(false)).toEqual(["offline-export", "local-folder"]);
    expect(firstAddKind(false)).toBe("local-folder");
  });
});

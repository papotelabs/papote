import { describe, expect, it } from "vitest";
import { PaneMarks } from "../views/paneMarks.ts";

describe("PaneMarks per root", () => {
  it("follows a rename made in a root not shown, and leaves the root shown's marks", () => {
    const marks = new PaneMarks();
    marks.setReadOnly("src/a.bin", true);
    marks.showRoot("", "fix-x");
    marks.setReadOnly("src/a.bin", true);
    marks.renamedAt("", "src", "lib");
    expect([...marks.readOnly]).toEqual(["src/a.bin"]);
    marks.showRoot("fix-x", "");
    expect([...marks.readOnly]).toEqual(["lib/a.bin"]);
  });

  it("ignores a rename in a root never kept", () => {
    const marks = new PaneMarks();
    marks.renamedAt("fix-y", "a", "b");
    expect(marks.dirtyAt("fix-y").size).toBe(0);
  });
});

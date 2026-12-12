// The `ui` shapes the frame's reader (`parseUi`) and the backend's check (`check.rs`) must read
// alike, in one table both languages run (test/ui-cases.json; the Rust side is the backend's
// `the_check_reads_the_shared_ui_cases_as_the_table_says`). The check may be stricter than the
// frame, never looser: `mockups.write` must refuse what would then draw as an error.

import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { parseUi } from "../shared/format.ts";

interface Case {
  name: string;
  source: string;
  frame: boolean;
  check: boolean;
}

const cases = JSON.parse(readFileSync(new URL("./ui-cases.json", import.meta.url), "utf8")) as Case[];

describe("the shared ui cases", () => {
  it.each(cases)("the frame reads $name as the table says", ({ source, frame }) => {
    expect(parseUi(source).ok).toBe(frame);
  });

  it("never let the check pass what the frame refuses", () => {
    expect(cases.filter((c) => c.check && !c.frame).map((c) => c.name)).toEqual([]);
  });

  it("draw `children: null` as no children, as the check reads it", () => {
    const read = parseUi('{ "tag": "ui-stack", "children": null }');
    expect(read.ok && read.value.root.children).toEqual([]);
  });
});

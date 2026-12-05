// A text field whose label is its accessible name only (`labelHidden`, ui/lib/fieldLabel.ts), and
// the `git-branch` icon (ui/lib/Icon.tsx): what Git's branch switcher needed of the library.

import { describe, expect, it } from "vitest";
import { ViewTree } from "../src/plugins/tree";
import { fieldLabel } from "../src/ui/lib/fieldLabel";
import { iconFor } from "../src/ui/lib/Icon";

describe("fieldLabel", () => {
  it("draws the label above the field by default", () => {
    expect(fieldLabel("Filter branches", undefined)).toEqual({ above: "Filter branches", name: undefined });
    expect(fieldLabel("Filter branches", false)).toEqual({ above: "Filter branches", name: undefined });
  });

  it("makes it the accessible name only with labelHidden", () => {
    expect(fieldLabel("Filter branches", true)).toEqual({ above: undefined, name: "Filter branches" });
  });

  it("is a prop a ui-text-field is accepted with", () => {
    const tree = new ViewTree();
    const field = { id: "f", kind: "element", tag: "ui-text-field", props: { label: "Filter branches", labelHidden: true, placeholder: "Filter branches" }, events: ["input"], children: [] };
    expect(tree.apply([{ op: "insert", parent: "~", index: 0, node: field }])).toEqual([]);
  });
});

describe("the git-branch icon", () => {
  it("is drawn, not the placeholder", () => {
    expect(iconFor("git-branch")).not.toBe(iconFor("no-such-icon"));
  });
});

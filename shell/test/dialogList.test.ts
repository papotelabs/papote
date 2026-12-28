// @vitest-environment jsdom
// A plugin view's `ui-listbox` inside its `ui-dialog` (Files' Go to file: a field, then 50
// results) scrolls itself, so the dialog's title and field stay in sight (RemoteChoices.tsx):
// before, the list was as tall as its options and the whole dialog scrolled. The rule is scoped
// to a dialog's body; jsdom lays nothing out, so what is checked is that the list carries it.

import { afterEach, describe, expect, it } from "vitest";
import { LIST_IN_DIALOG, Listbox } from "../src/ui/plugins/RemoteChoices";
import { cleanMounts, mountPart } from "./editorMount";

afterEach(cleanMounts);

describe("a view's list in a dialog", () => {
  it("is capped to the window and scrolls itself, only inside a dialog's body", () => {
    const rules = ["max-block-[max(9rem,100dvh_-_17rem)]", "overflow-y-auto", "overscroll-contain"].map((r) => `[.ui-dialog-body_&]:${r}`);
    expect(LIST_IN_DIALOG.split(" ")).toEqual(rules);
    const options = ["a.ts", "b.ts"].map((name) => ({ value: `src/${name}`, label: name, detail: "src" }));
    const list = mountPart(Listbox, "ui-listbox", { label: "Files", options }, {}).host.querySelector("[role=listbox]");
    expect(list?.querySelectorAll("[role=option]")).toHaveLength(2);
    expect(rules.filter((r) => list?.classList.contains(r) !== true)).toEqual([]);
  });
});

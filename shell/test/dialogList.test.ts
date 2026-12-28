// @vitest-environment jsdom
// A plugin view's `ui-listbox` inside its `ui-dialog` (Files' Go to file: a field, then 50
// results) scrolls itself, so the dialog's title and field stay in sight (RemoteChoices.tsx):
// before, the list was as tall as its options and the whole dialog scrolled. The rule is scoped
// to a dialog's body; jsdom lays nothing out, so what is checked is that the list carries it.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it } from "vitest";
import { Listbox as LibListbox } from "../src/ui/lib/Listbox";
import { LIST_IN_DIALOG, Listbox } from "../src/ui/plugins/RemoteChoices";
import { cleanMounts, mountPart } from "./editorMount";

const OPTIONS = Array.from({ length: 50 }, (_, i) => {
  const name = `f${String(i)}.ts`;
  return { value: `src/${name}`, label: name, detail: "src" };
});

afterEach(cleanMounts);

describe("a view's list in a dialog", () => {
  it("is capped to the window and scrolls itself, only inside a dialog's body", () => {
    const rules = LIST_IN_DIALOG.split(" ");
    expect(rules.every((r) => r.startsWith("[.ui-dialog-body_&]:"))).toBe(true);
    expect(rules.map((r) => r.slice(r.indexOf(":") + 1))).toEqual([
      "max-block-[max(9rem,100dvh_-_17rem)]",
      "overflow-y-auto",
      "overscroll-contain",
    ]);
  });

  it("carries the rule on the list a view draws, with all its options", () => {
    const m = mountPart(Listbox, "ui-listbox", { label: "Files", options: OPTIONS }, {});
    const list = m.host.querySelector("[role=listbox]");
    expect(list?.querySelectorAll("[role=option]")).toHaveLength(50);
    for (const rule of LIST_IN_DIALOG.split(" ")) expect(list?.classList.contains(rule)).toBe(true);
  });

  it("leaves the shell's own lists as they were", () => {
    const host = document.createElement("div");
    document.body.append(host);
    const dispose = render(() => createComponent(LibListbox, { label: "Models", options: OPTIONS }), host);
    expect(host.querySelector("[role=listbox]")?.className).not.toContain("ui-dialog-body");
    dispose();
  });
});

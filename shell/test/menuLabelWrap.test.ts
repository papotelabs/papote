// @vitest-environment jsdom
// A menu item's label (ui/lib/Menu.tsx): one that does not fit the panel's cap (the Terminal's
// "Developer Command Prompt for VS 2022 (default)") wraps onto a second line, long words breaking,
// and is cut after two, instead of being cut at one; the keys beside it keep their width. jsdom
// lays nothing out, so what is checked is the rules each part carries.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it } from "vitest";
import { Menu, MenuItem } from "../src/ui/lib/Menu";
import { stubLayout } from "./editorMount";

const LONG = "Developer Command Prompt for VS 2022 (default)";
const classesOf = (el: Element | null | undefined): string[] => [...(el?.classList ?? [])];

let dispose: (() => void) | undefined;
beforeAll(stubLayout);
afterEach(() => { dispose?.(); });

describe("a menu item's label", () => {
  it("wraps onto a second line and is cut after it, long words breaking, the keys beside it not squeezed", () => {
    const item = () => createComponent(MenuItem, { label: LONG, icon: "terminal", checked: true, keys: "Ctrl ↵", "data-menu-item": "long" });
    dispose = render(() => createComponent(Menu, { open: true, label: "New terminal", onClose: () => undefined, get children() { return item(); } }), document.body);
    const row = document.querySelector('[data-menu-item="long"]');
    const label = row?.querySelector(".ui-menu-label");
    expect(label?.textContent).toBe(LONG);
    expect(classesOf(label)).toEqual(expect.arrayContaining(["line-clamp-2", "[overflow-wrap:anywhere]"]));
    // Not the one line it was cut at.
    expect(classesOf(label)).not.toContain("truncate");
    expect(classesOf(label)).not.toContain("whitespace-nowrap");
    // The label's box takes the room left and may be narrower than its text; the keys, at the row's end, keep theirs.
    expect(classesOf(label?.parentElement)).toEqual(expect.arrayContaining(["flex-1", "min-inline-0"]));
    expect(row?.lastElementChild?.textContent).toBe("Ctrl ↵");
    expect(classesOf(row?.lastElementChild)).toEqual(expect.arrayContaining(["ms-auto", "flex-none"]));
  });
});

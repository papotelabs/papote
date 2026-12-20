// @vitest-environment jsdom
// A menu's check column (ui/lib/Menu.tsx): a plain item keeps the column, empty, and CSS shows it
// only in a panel that holds a check item, so the labels of a mixed menu line up.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { Menu, MenuDivider, MenuItem } from "../src/ui/lib/Menu";

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
});

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

const need = <T extends Element>(found: T | null, what: string): T => {
  if (!found) throw new Error(`no ${what}`);
  return found;
};

function draw() {
  dispose = render(
    () => createComponent(Menu, {
      open: true,
      label: "Log tools",
      onClose: () => undefined,
      get children() {
        return [
          createComponent(MenuItem, { label: "Errors", checked: true, "data-menu-item": "on" }),
          createComponent(MenuItem, { label: "Trace", checked: false, "data-menu-item": "off" }),
          createComponent(MenuDivider, {}),
          createComponent(MenuItem, { label: "Copy all", icon: "copy", "data-menu-item": "plain" }),
        ];
      },
    }),
    document.body,
  );
  const column = (id: string) => {
    const item = need(document.querySelector<HTMLElement>(`[data-menu-item="${id}"]`), `item ${id}`);
    const columns = item.querySelectorAll<HTMLElement>(".ui-menu-check");
    expect(columns).toHaveLength(1);
    const first = need(item.firstElementChild, "first child");
    expect(first).toBe(columns[0]);
    return { item, column: first };
  };
  return { on: column("on"), off: column("off"), plain: column("plain") };
}

describe("a menu item's check column", () => {
  it("is the first thing in every item, with the mark only in a checked one", () => {
    const { on, off, plain } = draw();
    expect(on.item.getAttribute("role")).toBe("menuitemcheckbox");
    expect(on.item.getAttribute("aria-checked")).toBe("true");
    expect(on.column.textContent).toBe("✓");
    expect(off.item.getAttribute("aria-checked")).toBe("false");
    expect(off.column.textContent).toBe("");
    expect(plain.item.getAttribute("role")).toBe("menuitem");
    expect(plain.item.hasAttribute("aria-checked")).toBe(false);
    expect(plain.column.textContent).toBe("");
    for (const c of [on, off, plain]) expect(c.column.getAttribute("aria-hidden")).toBe("true");
  });

  it("is hidden in a plain item unless its panel holds a check item", () => {
    const { on, off, plain } = draw();
    const panel = need(document.querySelector("[role=menu]"), "panel");
    // The rule's hooks: the panel's class and the check items' role.
    expect(panel.classList.contains("ui-menu")).toBe(true);
    expect(plain.column.classList.contains("hidden")).toBe(true);
    expect(plain.column.className).toContain("[.ui-menu:has([role=menuitemcheckbox])_&]:block");
    // A check item's column always shows, and both are the same width.
    for (const c of [on, off]) expect(c.column.classList.contains("hidden")).toBe(false);
    const width = [...on.column.classList].filter((c) => c.startsWith("inline-"));
    expect(width).toHaveLength(1);
    expect([...plain.column.classList].filter((c) => c.startsWith("inline-"))).toEqual(width);
  });
});

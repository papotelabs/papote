// @vitest-environment jsdom
// A menu item's label (ui/lib/Menu.tsx): one that does not fit the panel's cap (the Terminal's
// "Developer Command Prompt for VS 2022 (default)") wraps onto a second line, long words breaking,
// and is cut after two, instead of being cut at one. The panel keeps its cap, and the check mark,
// icon and keys keep their places beside the label. jsdom lays nothing out, so what is checked is
// the rules each part carries.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { Menu, MenuItem } from "../src/ui/lib/Menu";

const LONG = "Developer Command Prompt for VS 2022 (default)";

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
});

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

function draw() {
  dispose = render(
    () => createComponent(Menu, {
      open: true,
      label: "New terminal",
      onClose: () => undefined,
      get children() {
        return [
          createComponent(MenuItem, { label: LONG, icon: "terminal", checked: true, keys: "Ctrl ↵", detail: "C:\\Program Files\\Microsoft Visual Studio", "data-menu-item": "long" }),
          createComponent(MenuItem, { label: "PowerShell", "data-menu-item": "short" }),
        ];
      },
    }),
    document.body,
  );
  const item = (id: string) => {
    const el = document.querySelector<HTMLElement>(`[data-menu-item="${id}"]`);
    if (!el) throw new Error(`no item ${id}`);
    return el;
  };
  return { long: item("long"), short: item("short") };
}

const classesOf = (el: Element | null | undefined): string[] => [...(el?.classList ?? [])];

describe("a menu item's label", () => {
  it("wraps onto a second line and is cut after it, long words breaking", () => {
    const { long, short } = draw();
    for (const item of [long, short]) {
      const labels = item.querySelectorAll(".ui-menu-label");
      expect(labels).toHaveLength(1);
      expect(classesOf(labels[0])).toEqual(expect.arrayContaining(["line-clamp-2", "[overflow-wrap:anywhere]"]));
      // Not the one line it was cut at.
      expect(classesOf(labels[0])).not.toContain("truncate");
      expect(classesOf(labels[0])).not.toContain("whitespace-nowrap");
    }
    expect(long.querySelector(".ui-menu-label")?.textContent).toBe(LONG);
    expect(short.querySelector(".ui-menu-label")?.textContent).toBe("PowerShell");
  });

  it("leaves the panel its cap, and the detail its one line", () => {
    const { long } = draw();
    const panel = document.querySelector("[role=menu]");
    expect(classesOf(panel)).toEqual(expect.arrayContaining(["inline-max", "min-inline-[12rem]", "max-inline-[min(22rem,calc(100vw-16px))]"]));
    expect(classesOf(long.querySelector(".ui-menu-detail"))).toContain("truncate");
  });

  it("keeps the check mark, the icon and the keys beside it, none of them squeezed by a long label", () => {
    const { long } = draw();
    // The row centres its parts on the label, one line or two.
    expect(classesOf(long)).toEqual(expect.arrayContaining(["flex", "items-center"]));
    const [check, icon, text, keys] = [...long.children];
    expect(long.children).toHaveLength(4);
    expect(check?.classList.contains("ui-menu-check")).toBe(true);
    expect(classesOf(check)).toContain("flex-none");
    expect(icon?.classList.contains("ui-icon")).toBe(true);
    // The label's box takes the room left and may be narrower than its text.
    expect(classesOf(text)).toEqual(expect.arrayContaining(["flex-1", "min-inline-0"]));
    expect(text?.firstElementChild?.classList.contains("ui-menu-label")).toBe(true);
    expect(keys?.textContent).toBe("Ctrl ↵");
    expect(classesOf(keys)).toEqual(expect.arrayContaining(["ms-auto", "flex-none"]));
  });
});

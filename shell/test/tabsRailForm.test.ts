// @vitest-environment jsdom
// The tabs rail's form (ui/frame/railForm.ts) and the person's collapse (state/layout.ts's
// `tabsCollapsed`): icons alone once collapsed at any width, else the form the window fits; the
// choice kept in `papote.layout` across reloads, and the palette's command toggling it.

import { createRoot } from "solid-js";
import { afterEach, describe, expect, it, vi } from "vitest";
import { LAYOUT_KEY, parseLayout, setTabsCollapsed, tabsCollapsed } from "../src/state/layout";
import { TABS_RAIL_COMMAND, shellCommands } from "../src/state/shellCommands";
import { RAIL_NARROW_QUERY, RAIL_WIDTH, createRailNarrow, railForm } from "../src/ui/frame/railForm";

afterEach(() => {
  setTabsCollapsed(false);
  vi.unstubAllGlobals();
});

describe("the rail's form", () => {
  it("is icons alone once collapsed, whatever the width; else the form the width fits", () => {
    expect(railForm(true, false)).toBe("icons");
    expect(railForm(true, true)).toBe("icons");
    expect(railForm(false, false)).toBe("labels");
    expect(railForm(false, true)).toBe("stacked");
  });

  it("takes the mockups' widths, the collapsed one about a 48px column", () => {
    expect(RAIL_WIDTH).toEqual({ labels: 176, stacked: 72, icons: 48 });
  });

  it("follows the window across the narrow query", () => {
    const listeners = new Set<() => void>();
    let narrow = false;
    vi.stubGlobal("matchMedia", (query: string) => {
      expect(query).toBe(RAIL_NARROW_QUERY);
      return {
        get matches() { return narrow; },
        addEventListener: (_: string, l: () => void) => { listeners.add(l); },
        removeEventListener: (_: string, l: () => void) => { listeners.delete(l); },
      };
    });
    createRoot((dispose) => {
      const isNarrow = createRailNarrow();
      expect(isNarrow()).toBe(false);
      narrow = true;
      for (const l of listeners) l();
      expect(isNarrow()).toBe(true);
      dispose();
    });
    // Its listener goes with its owner.
    expect(listeners.size).toBe(0);
  });

  it("is never narrow without matchMedia", () => {
    vi.stubGlobal("matchMedia", undefined);
    createRoot((dispose) => {
      expect(createRailNarrow()()).toBe(false);
      dispose();
    });
  });
});

describe("the collapse, kept", () => {
  const stored = (): unknown => JSON.parse(localStorage.getItem(LAYOUT_KEY) ?? "{}");

  it("is read from the stored layout, expanded unless it says true", () => {
    expect(parseLayout({ tabsCollapsed: true }).tabsCollapsed).toBe(true);
    expect(parseLayout({ tabsCollapsed: "yes" }).tabsCollapsed).toBe(false);
    expect(parseLayout(null).tabsCollapsed).toBe(false);
  });

  it("is written to the stored layout when it changes", () => {
    setTabsCollapsed(true);
    expect(tabsCollapsed()).toBe(true);
    expect(stored()).toMatchObject({ tabsCollapsed: true });
    setTabsCollapsed(false);
    expect(stored()).toMatchObject({ tabsCollapsed: false });
  });

  it("is toggled by the palette's command, which has no default key", async () => {
    const command = shellCommands("dev").find((c) => c.def === TABS_RAIL_COMMAND);
    expect(command).toBeDefined();
    expect(TABS_RAIL_COMMAND.defaults).toEqual([]);
    expect(TABS_RAIL_COMMAND.palette).toBe(true);
    await command?.run({}, "palette");
    expect(tabsCollapsed()).toBe(true);
    await command?.run({}, "palette");
    expect(tabsCollapsed()).toBe(false);
  });
});

// @vitest-environment jsdom
// How `ui-tabs` (ui/lib/Tabs.tsx) lets its tabs share the strip in the default look: a label carries
// its widths (`data-label`) and is once in the text; the browser look keeps its own label. A mark of
// an icon alone is a compact pill, one with a text keeps room after it. jsdom lays nothing out: the
// widths themselves are looked at on screen. The fade and the wheel: tabsAddFade.test.ts.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it } from "vitest";
import { Tabs, type TabItem } from "../src/ui/lib/Tabs";

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
});

function mount(tab: Partial<TabItem>, look?: "browser"): HTMLElement {
  const tabs: TabItem[] = [{ key: "a", label: "Windows PowerShell", ...tab }];
  dispose = render(() => createComponent(Tabs, { label: "Sessions", look, tabs }), document.body);
  const strip = document.querySelector<HTMLElement>('[role="tablist"]');
  if (!strip) throw new Error("no strip was drawn");
  return strip;
}

describe("a tab's label", () => {
  it("is once in the text, its widths in data-label", () => {
    const strip = mount({ current: true });
    expect(strip.querySelector<HTMLElement>(".ui-tab-label")?.dataset.label).toBe("Windows PowerShell");
    expect(strip.querySelector('[role="tab"]')?.textContent).toBe("Windows PowerShell");
  });

  it("keeps its own sizes in the browser look", () => {
    const strip = mount({}, "browser");
    expect(strip.querySelector("[data-label]")).toBeNull();
    expect(strip.querySelector(".ui-tab-label")?.textContent).toBe("Windows PowerShell");
  });
});

// QA f_01MB9SWZMPNHA24DRSQQK2DDEE: 20 browser tabs at 400 px shrank each to 17 px, their icon and ✕
// spilling under the next tab, whose button then took the click on ✕.
describe("a tab of the browser look", () => {
  it("keeps room for its icon, a few letters and its ✕, so a full strip scrolls instead", () => {
    const tab = mount({ closable: true, icon: "globe" }, "browser").querySelector<HTMLElement>("[data-key]");
    expect(tab?.classList.contains("min-inline-0")).toBe(false);
    expect(tab?.classList.contains("min-inline-[7.5rem]")).toBe(true);
    expect(tab?.querySelector(".ui-tab-x")?.classList.contains("flex-none")).toBe(true);
  });

  // The list is as wide as its tabs ask: a flex basis is left out of that, and squeezed them beside free room.
  it("asks for its 15rem as a width, so the list leaves it that room", () => {
    const tab = mount({ closable: true }, "browser").querySelector<HTMLElement>("[data-key]");
    expect(tab?.classList.contains("inline-[15rem]")).toBe(true);
    expect(tab?.classList.contains("flex-[0_1_auto]")).toBe(true);
  });

  it("has its mark give way, cut down to its icon, so the title shows and the ✕ stays clear", () => {
    const mark = { icon: "bot", text: "Stop sharing check", label: "opened by an agent" };
    const pill = mount({ closable: true, mark }, "browser").querySelector(".ui-tab-mark");
    expect(pill?.classList.contains("flex-none")).toBe(false);
    expect(pill?.classList.contains("flex-[0_2_auto]")).toBe(true);
    expect(pill?.classList.contains("overflow-hidden")).toBe(true);
    dispose?.();
    const other = mount({ closable: true, mark }).querySelector(".ui-tab-mark");
    expect(other?.classList.contains("flex-none")).toBe(true);
  });
});

describe("a tab's mark", () => {
  it("with an icon alone is a compact pill, as wide on both sides", () => {
    const pill = mount({ mark: { icon: "bot", label: "opened by an agent" } }).querySelector(".ui-tab-mark");
    expect(pill?.classList.contains("px-[0.3rem]")).toBe(true);
    expect(pill?.classList.contains("pe-[0.4rem]")).toBe(false);
    expect(pill?.querySelector(".ui-tab-mark-text")).toBeNull();
  });

  it("with a text keeps it, with room after it", () => {
    const pill = mount({ mark: { icon: "bot", text: "Fix the build", label: "opened by an agent" } }).querySelector(".ui-tab-mark");
    expect(pill?.classList.contains("pe-[0.4rem]")).toBe(true);
    expect(pill?.querySelector(".ui-tab-mark-text")?.textContent).toBe("Fix the build");
  });
});

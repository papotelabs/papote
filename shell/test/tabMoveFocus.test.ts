// A tab moved with Ctrl+Shift+← → keeps the focus once the caller draws the new order, though a
// plugin view draws the moved `ui-tab` anew (tabMoveFocus.ts, used by Tabs.tsx).

import { describe, expect, it } from "vitest";
import { moveSettled, orderOf } from "../src/ui/lib/tabMoveFocus";
import tabsSource from "../src/ui/lib/Tabs.tsx?raw";

const asked = (key: string, keys: string[]) => ({ key, order: orderOf(keys) });

describe("the focus after a keyboard move", () => {
  it("waits while the strip still shows the order the move was asked from", () => {
    expect(moveSettled(asked("b", ["a", "b", "c"]), ["a", "b", "c"])).toBe("wait");
  });

  it("goes to the moved tab once the order changes", () => {
    expect(moveSettled(asked("b", ["a", "b", "c"]), ["a", "c", "b"])).toBe("focus");
    // A second move from there is asked from the new order.
    expect(moveSettled(asked("b", ["a", "c", "b"]), ["a", "c", "b"])).toBe("wait");
  });

  it("waits while the moved tab is not drawn (between its removal and its insert, or closed)", () => {
    expect(moveSettled(asked("b", ["a", "b", "c"]), ["a", "c"])).toBe("wait");
  });

  it("is what the strip does on Ctrl+Shift+← →, and a press or another key forgets it", () => {
    expect(tabsSource).toContain("moveSettled(pending, keys)");
    expect(tabsSource).toMatch(/pending = \{ key: tab\.key, order: orderOf\(/);
    expect(tabsSource).toContain("onPointerDown={(e) => { pending = null;");
  });
});

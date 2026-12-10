// A view's `ui-menu-item` with `open` or `copyText` (wiki: Remote rendering, "Leaving the view").

import { describe, expect, it } from "vitest";
import { COMPONENTS } from "@papote/plugin";
import { menuItemAct } from "../src/ui/plugins/menuItemActModel";

describe("a menu item's own action", () => {
  it("opens an https: address and shows its host", () => {
    expect(menuItemAct({ label: "Repository", open: "https://github.com/papotelabs/papote" }, undefined))
      .toEqual({ kind: "open", href: "https://github.com/papotelabs/papote", host: "github.com" });
  });

  it("is refused, so drawn disabled, for another scheme or both props", () => {
    for (const open of ["http://github.com", "javascript:alert(1)", "file:///etc/passwd", "https://u:p@example.com", 42]) {
      expect(menuItemAct({ label: "x", open }, ["clipboard.write"]).kind).toBe("refused");
    }
    expect(menuItemAct({ label: "x", open: "https://a.dev", copyText: "a" }, ["clipboard.write"]).kind).toBe("refused");
  });

  it("copies only with the grant clipboard.write", () => {
    expect(menuItemAct({ label: "Copy PID", copyText: "42" }, ["clipboard.write"])).toEqual({ kind: "copy", text: "42" });
    expect(menuItemAct({ label: "Copy PID", copyText: "42" }, ["capture.window"]).kind).toBe("refused");
    expect(menuItemAct({ label: "Copy PID", copyText: "42" }, undefined).kind).toBe("refused");
    expect(menuItemAct({ label: "Copy PID", copyText: 42 }, ["clipboard.write"]).kind).toBe("refused");
  });

  it("does nothing of its own without either prop", () => {
    expect(menuItemAct({ label: "Rename" }, undefined)).toEqual({ kind: "none" });
    expect(menuItemAct({ label: "Rename", open: null }, undefined)).toEqual({ kind: "none" });
  });

  it("is a prop of the contract, so the shell does not refuse it", () => {
    expect(COMPONENTS["ui-menu-item"].props).toEqual(expect.arrayContaining(["open", "copyText"]));
  });
});

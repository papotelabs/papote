// @vitest-environment jsdom
// The setup file (test/keptSetup.ts): a kept value one test sets never reaches the next test of
// the same file, in memory or in storage; the other `papote.*` keys stay. The two tests run in order.

import { describe, expect, it } from "vitest";
import { keptRead, keptSignal, keptStore } from "../src/state/kept";
import { KEPT_KEY } from "./keptSetup";

const [mode, setMode] = keptSignal("setup.mode", "list", keptRead.oneOf(["list", "grid"]));
const sizes = keptStore("setup.size", 0, keptRead.number(0, 100), { scope: "workspace" });

describe("tests start clean", () => {
  it("a test sets kept values, and a key of its own", () => {
    setMode("grid");
    sizes.set("dev", 40);
    localStorage.setItem("papote.layout", "{}");
    localStorage.setItem("papote.@h.example:1/ui.other:x", "{}");
    expect(mode()).toBe("grid");
  });

  it("the next one finds the defaults, and the other keys still there", () => {
    expect(mode()).toBe("list");
    expect(sizes.get("dev")).toBe(0);
    expect(Object.keys(localStorage).filter((k) => k.startsWith("papote."))).toEqual(["papote.layout"]);
    localStorage.removeItem("papote.layout");
  });

  it("knows the kept keys of every server, and no other", () => {
    for (const k of ["papote.ui.a", "papote.ui.a:b", "papote.@h:1/ui.a:b"]) expect(KEPT_KEY.test(k), k).toBe(true);
    for (const k of ["papote.layout", "papote.draft.c", "papote.@h:1/draft.c", "papote.uix"]) expect(KEPT_KEY.test(k), k).toBe(false);
  });
});

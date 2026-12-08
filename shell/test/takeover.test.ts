// Which power plugins change Papote's interface, and how (plugins/takeover.ts; wiki: Plugin sandbox ›
// Changing the interface): only a plugin whose grant records `power`, not failed, with its `ui` there, in plugin id
// order, the first winning a target; nothing in safe mode or outside a workspace. The shell's list
// of replaceable views is the core's.

import { describe, expect, it } from "vitest";
import rust from "../../crates/papote-core/src/plugin/power_ui.rs?raw";
import { REPLACEABLE_VIEWS, anyTakeover, computeTakeover, injectsAt, replacementOf } from "../src/plugins/takeover";
import { powerPlugin, snapshotOf as snapshot } from "./powerFixtures";

const bar = { target: "shell.statusBar", view: "ui/bar.js", mode: "replace" as const };

describe("computeTakeover", () => {
  it("takes a power plugin's replacements, injects, styles, module and hooks", () => {
    const t = computeTakeover("w", snapshot(powerPlugin("skin", {
      replace: [bar, { target: "ui-chart", view: "ui/chart.js", mode: "replace", shadow: false }],
      inject: [{ id: "clock", place: "header.end", view: "ui/clock.js" }],
      styles: ["ui/a.css"],
      module: "ui/start.js",
      hooks: { navigation: "write" },
    })), false);
    expect(replacementOf(t, "shell.statusBar")).toMatchObject({ plugin: "skin", pluginName: "SKIN", view: "ui/bar.js", mode: "replace", shadow: true });
    expect(replacementOf(t, "ui-chart")?.shadow).toBe(false);
    expect(injectsAt(t, "header.end").map((i) => i.id)).toEqual(["clock"]);
    expect(t.styles).toEqual([{ plugin: "skin", pluginName: "SKIN", path: "ui/a.css" }]);
    expect(t.modules.map((m) => m.path)).toEqual(["ui/start.js"]);
    expect(t.hooks).toEqual([{ plugin: "skin", pluginName: "SKIN", hooks: { navigation: "write" } }]);
    expect(anyTakeover(t)).toBe(true);
  });

  it("leaves out a plugin without power, a failed one, one not added, one whose ui is null", () => {
    const noUi = powerPlugin("d", {});
    noUi.ui = null;
    const t = computeTakeover("w", snapshot(
      powerPlugin("a", { replace: [bar] }, { power: false }),
      powerPlugin("b", { replace: [bar] }, { state: "failed" }),
      powerPlugin("c", { replace: [bar] }, { added: false }),
      noUi,
    ), false);
    expect(t.replaces).toEqual([]);
    expect(anyTakeover(t)).toBe(false);
  });

  it("keeps a plugin that is merely idle or stopped", () => {
    const t = computeTakeover("w", snapshot(powerPlugin("a", { replace: [bar] }, { state: "stopped-idle" })), false);
    expect(replacementOf(t, "shell.statusBar")?.plugin).toBe("a");
  });

  it("gives a target to the first plugin by id, lists the other, and keeps every inject in id then manifest order", () => {
    const t = computeTakeover("w", snapshot(
      powerPlugin("zeta", { replace: [bar], inject: [{ id: "z1", place: "overlay", view: "z.js" }] }),
      powerPlugin("alpha", { replace: [bar], inject: [{ id: "a1", place: "overlay", view: "a.js" }, { id: "a2", place: "overlay", view: "b.js" }] }),
    ), false);
    expect(replacementOf(t, "shell.statusBar")?.plugin).toBe("alpha");
    expect(t.conflicts).toEqual([{ target: "shell.statusBar", winner: "alpha", loser: "zeta" }]);
    expect(injectsAt(t, "overlay").map((i) => i.id)).toEqual(["a1", "a2", "z1"]);
  });

  it("is empty in safe mode, outside a workspace, and before the snapshot", () => {
    const s = snapshot(powerPlugin("a", { replace: [bar], styles: ["x.css"], module: "m.js" }));
    for (const t of [computeTakeover("w", s, true), computeTakeover(null, s, false), computeTakeover("w", undefined, false)]) {
      expect(t.replaces).toEqual([]);
      expect(t.styles).toEqual([]);
      expect(t.modules).toEqual([]);
      expect(anyTakeover(t)).toBe(false);
    }
  });
});

describe("REPLACEABLE_VIEWS", () => {
  it("names the same view ids, in the same order, as the core's UI_VIEW_IDS", () => {
    const block = /pub const UI_VIEW_IDS: \[&str; \d+\] = \[([^\]]*)\];/.exec(rust)?.[1] ?? "";
    const ids = [...block.matchAll(/"([^"]+)"/g)].map((m) => m[1]);
    expect(ids.length).toBeGreaterThan(0);
    expect(REPLACEABLE_VIEWS.map((v) => v.id)).toEqual(ids);
  });
});

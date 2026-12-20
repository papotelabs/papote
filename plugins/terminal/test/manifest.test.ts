// The manifest, checked for what this plugin promises: the grant, the tab acting for the person,
// the declared view path, and settings whose defaults and ranges are the core's clamps
// (crates/papote-terminal/src/session/mod.rs, crates/papote-plugin-host/src/requests_terminal_create.rs).

import { describe, expect, it } from "vitest";
import manifest from "../plugin.json" with { type: "json" };

type Setting = { type: string; default?: unknown; minimum?: number; maximum?: number; oneOf?: { const: string }[] };
const settings = manifest.settings as Record<string, Setting>;

describe("plugin.json", () => {
  it("asks for the terminal grant and nothing else", () => {
    expect(manifest.permissions).toEqual(["capability:terminal", "capability:terminal.person"]);
    expect(manifest.backend).toEqual({ kind: "wasm", component: "dist/backend/terminal.wasm" });
  });

  it("marks the tab and the Dashboard panel as acting for the person, and nothing else does", () => {
    expect(manifest.contribute["shell.tab"]).toEqual([
      { id: "terminal", title: "Terminal", icon: "terminal", view: "dist/views/tab.js", actsForPerson: true },
    ]);
    expect(manifest.contribute["dashboard.panel"]).toEqual([
      expect.objectContaining({ id: "sessions", title: "Terminals", view: "dist/views/panel/sessions.js", width: 2, height: "fit", actsForPerson: true }),
    ]);
    const acting = Object.entries(manifest.contribute).flatMap(([slot, list]) => (list as { id?: string; actsForPerson?: boolean }[]).filter((e) => e.actsForPerson === true).map((e) => `${slot}:${e.id}`));
    expect(acting).toEqual(["shell.tab:terminal", "dashboard.panel:sessions"]);
    expect(manifest.contribute["shell.status"][0]).toMatchObject({ id: "sessions", handler: "status" });
    expect(manifest.contribute["shell.command"][0]).toMatchObject({ id: "new", handler: "newTerminal" });
  });

  it("offers the strip tab's menu with the session, its items those the backend relays", () => {
    expect(manifest.offer).toEqual({
      tab: {
        kind: "menu",
        context: { session: "string", named: "string", first: "bool", last: "bool", ended: "bool", restartable: "bool", restored: "bool" },
      },
    });
    // The backend's `menu::ITEMS`, in the same order.
    expect(manifest.contribute["shell.menu"].map((m) => [m.id, m.place, m.handler])).toEqual([
      ["restart", "terminal.tab", "menu.run"],
      ["rename", "terminal.tab", "menu.run"],
      ["reset", "terminal.tab", "menu.run"],
      ["duplicate", "terminal.tab", "menu.run"],
      ["move-left", "terminal.tab", "menu.run"],
      ["move-right", "terminal.tab", "menu.run"],
      ["close", "terminal.tab", "menu.run"],
      ["close-ended", "terminal.tab", "menu.run"],
    ]);
  });

  it("names every contribution as the manifest reader takes it: lowercase letters, digits, '-' and '_'", () => {
    for (const list of Object.values(manifest.contribute)) {
      for (const entry of list as { id: string }[]) expect(entry.id).toMatch(/^[a-z0-9_-]+$/);
    }
  });

  it("hides Move left on the first tab and Move right on the last", () => {
    const when = (id: string) => (manifest.contribute["shell.menu"].find((m) => m.id === id) as { when?: unknown }).when;
    expect(when("move-left")).toEqual({ context: { first: false } });
    expect(when("move-right")).toEqual({ context: { last: false } });
    expect(when("duplicate")).toBeUndefined();
    expect(when("restart")).toEqual({ context: { restartable: true } });
    expect(when("close-ended")).toEqual({ context: { ended: true } });
    expect(when("rename")).toEqual({ context: { restored: false } });
    expect(when("reset")).toEqual({ context: { named: "?*", restored: false } });
  });

  it("gives the limits the core's ranges and defaults", () => {
    const ranges: Record<string, [number, number, number]> = {
      maxSessions: [1, 64, 16],
      replayKiB: [256, 32768, 2048],
      scrollbackLines: [100, 50000, 10000],
      agentLogLines: [100, 50000, 5000],
      agentReadChars: [1000, 200000, 20000],
      agentReadLines: [1, 2000, 200],
      agentWaitMaxS: [5, 110, 100],
      fontSize: [8, 32, 13],
    };
    for (const [key, [min, max, def]] of Object.entries(ranges)) {
      expect([settings[key]?.minimum, settings[key]?.maximum, settings[key]?.default], key).toEqual([min, max, def]);
    }
  });

  it("offers only the starting shares the core accepts", () => {
    expect(settings.shareNewSessions?.oneOf?.map((o) => o.const)).toEqual(["none", "read"]);
    expect(settings.shareNewSessions?.default).toBe("none");
    expect(settings.agentsMayCreate?.default).toBe(true);
  });

  it("keeps a cloned repository's settings file from sharing sessions or turning off the paste guard", () => {
    // Inert from the file until the person approves the value (wiki: Plugin manifest, Stored values).
    const sensitive = Object.entries(settings).filter(([, s]) => (s as { sensitive?: boolean }).sensitive === true).map(([k]) => k);
    expect(sensitive.sort()).toEqual(["shareNewSessions", "warnMultilinePaste"]);
  });

  it("keeps every default inside its own schema", () => {
    for (const [key, s] of Object.entries(settings)) {
      if (s.oneOf) expect(s.oneOf.map((o) => o.const), key).toContain(s.default);
      if (typeof s.default === "number") {
        expect(s.default, key).toBeGreaterThanOrEqual(s.minimum ?? -Infinity);
        expect(s.default, key).toBeLessThanOrEqual(s.maximum ?? Infinity);
      }
    }
  });
});

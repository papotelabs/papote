// The terminal reads its tokens again when the theme switches (wiki: Terminal widget, "Look"), and
// reads the new palette: setThemeChoice moves the theme's signal before it writes
// `<html data-theme>`, so a read in the effect itself took the old one (the screens stayed dark
// on Light). Here the "tokens" are the attribute the stylesheets key on.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const root = { dataset: {} as Record<string, string> };

beforeEach(() => {
  vi.resetModules();
  root.dataset = { theme: "dark" };
  vi.stubGlobal("document", { documentElement: root });
  const stored = new Map([["papote.theme", "dark"]]);
  vi.stubGlobal("localStorage", {
    getItem: (k: string) => stored.get(k) ?? null,
    setItem: (k: string, v: string) => { stored.set(k, v); },
    removeItem: (k: string) => { stored.delete(k); },
  });
});
afterEach(() => { vi.unstubAllGlobals(); });

/** Solid, the theme and the widget's helper, fresh: the modules are reset, Solid with them. */
async function setup() {
  const { createRoot } = await import("solid-js");
  const state = await import("../src/state/theme");
  const { onThemeSwitch } = await import("../src/terminal/theme");
  const reads: (string | undefined)[] = [];
  const dispose = createRoot((d) => {
    onThemeSwitch(state.themeMode, () => { reads.push(root.dataset.theme); });
    return d;
  });
  return { ...state, reads, dispose };
}

const settle = () => new Promise<void>((r) => { queueMicrotask(r); });

describe("onThemeSwitch", () => {
  it("reads after the switch has drawn the new theme, both ways", async () => {
    const { setThemeChoice, reads } = await setup();
    setThemeChoice("light");
    await settle();
    expect(reads).toEqual(["light"]);
    setThemeChoice("dark");
    await settle();
    expect(reads).toEqual(["light", "dark"]);
  });

  it("does not read before any switch, and once for switches within one task", async () => {
    const { setThemeChoice, reads } = await setup();
    await settle();
    expect(reads).toEqual([]);
    setThemeChoice("light");
    setThemeChoice("dark");
    await settle();
    expect(reads).toEqual(["dark"]);
  });

  it("does not read once its widget is gone", async () => {
    const { setThemeChoice, reads, dispose } = await setup();
    setThemeChoice("light");
    dispose();
    await settle();
    expect(reads).toEqual([]);
  });
});

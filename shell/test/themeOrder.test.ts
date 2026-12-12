// setThemeChoice draws `<html data-theme>` before it moves the signal, so an effect on themeMode()
// that reads the CSS tokens sees the new palette, not the one before.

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

describe("setThemeChoice", () => {
  it("has the new data-theme in place when an effect on themeMode() runs", async () => {
    const { createRoot, createEffect } = await import("solid-js");
    const { setThemeChoice, themeMode } = await import("../src/state/theme");
    const seen: [string, string | undefined][] = [];
    const dispose = createRoot((d) => {
      createEffect(() => { seen.push([themeMode(), root.dataset.theme]); });
      return d;
    });
    setThemeChoice("light");
    setThemeChoice("dark");
    setThemeChoice("system");
    dispose();
    expect(seen).toEqual([["dark", "dark"], ["light", "light"], ["dark", "dark"], ["light", undefined]]);
  });
});

// Settings › Appearance: the theme choice, what it sets on <html>, and the dark palette's two
// blocks in theme.css (one for Dark, one for System on a dark OS), which must stay equal.

import { describe, expect, it } from "vitest";
import boot from "../public/theme-boot.js?raw";
import base from "../src/styles/base.css?raw";
import css from "../src/styles/theme.css?raw";
import { THEME_CHOICES, THEME_KEY, parseThemeChoice, resolveMode, themeAttribute } from "../src/state/theme";

describe("theme choice", () => {
  it("reads only light and dark; anything else is System", () => {
    expect(parseThemeChoice("light")).toBe("light");
    expect(parseThemeChoice("dark")).toBe("dark");
    for (const v of [null, undefined, "", "system", "Dark", "auto", 1, {}]) expect(parseThemeChoice(v)).toBe("system");
  });

  it("sets data-theme for an explicit choice, none for System", () => {
    expect(themeAttribute("light")).toBe("light");
    expect(themeAttribute("dark")).toBe("dark");
    expect(themeAttribute("system")).toBeNull();
  });

  it("resolves System from the OS, keeps an explicit choice", () => {
    expect(resolveMode("system", true)).toBe("dark");
    expect(resolveMode("system", false)).toBe("light");
    expect(resolveMode("light", true)).toBe("light");
    expect(resolveMode("dark", false)).toBe("dark");
    expect(THEME_CHOICES).toEqual(["system", "light", "dark"]);
  });

  it("shares its key with theme-boot.js", () => {
    expect(boot).toContain(`localStorage.getItem("${THEME_KEY}")`);
  });
});

/** The declarations of the first block that `opener` starts, one per line, trimmed. */
function block(css: string, opener: string): string[] {
  const start = css.indexOf(opener);
  expect(start).toBeGreaterThanOrEqual(0);
  const body = css.slice(start + opener.length, css.indexOf("}", start));
  return body.split(/\r?\n/).map((l) => l.trim()).filter((l) => l.length > 0);
}

describe("theme.css", () => {
  it("draws Dark and System-on-a-dark-OS with the same palette", () => {
    const dark = block(css, ':root[data-theme="dark"] {');
    const system = block(css, ':root:not([data-theme="light"]) {');
    expect(dark).toContain("color-scheme: dark;");
    expect(system).toEqual(dark);
  });

  it("gives every colour token of base.css a dark value", () => {
    const names = (text: string) => new Set([...text.matchAll(/(--[a-z0-9-]+):/g)].map((m) => m[1]));
    const dark = names(block(css, ':root[data-theme="dark"] {').join("\n"));
    const root = block(base, ":root {").join("\n");
    const colours = [...names(root)].filter((n) => n !== undefined && /#[0-9a-f]{3,8}\b|rgb\(/i.test(root.split(`${n}:`)[1]?.split(";")[0] ?? ""));
    expect(colours.length).toBeGreaterThan(20);
    for (const n of colours) expect(dark.has(n), n).toBe(true);
  });
});

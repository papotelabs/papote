// The terminal's tokens (wiki: Terminal widget, "Look" and "Accessibility"): each `--term-*` is the
// log's by default, so its text and sixteen ANSI colours are at 4.5:1 or more on its ground in
// the light palette (base.css) and the dark one (theme.css), and xterm's theme takes every token.

import { describe, expect, it } from "vitest";
import base from "../src/styles/base.css?raw";
import theme from "../src/styles/theme.css?raw";
import { contrast, MIN_CONTRAST, parseColor, type Rgb } from "../src/log/contrast";
import { TERM_TOKENS, terminalTheme } from "../src/terminal/theme";

/** The first value of each `--name` in `css`. */
function tokens(css: string): Map<string, string> {
  const out = new Map<string, string>();
  for (const m of css.matchAll(/--([\w-]+):\s*([^;]+);/g)) {
    const [, name, value] = m;
    if (name && value && !out.has(name)) out.set(name, value.trim());
  }
  return out;
}

/** `--name` as a colour, `var(--x)` followed first in `vars`, then in `fallback`. */
function color(vars: Map<string, string>, name: string, fallback: Map<string, string>): Rgb {
  let v = fallback.get(name);
  for (let n = 0; n < 4 && v?.startsWith("var(--"); n += 1) {
    const ref = v.slice(6, -1);
    v = vars.get(ref) ?? fallback.get(ref);
  }
  const rgb = v === undefined ? null : parseColor(v);
  if (!rgb) throw new Error(`--${name} is not a colour: ${v ?? "absent"}`);
  return rgb;
}

const light = tokens(base);
const TEXTS = ["term-fg", ...Array.from({ length: 16 }, (_, i) => `term-ansi-${i}`)];

describe.each([
  ["light", light],
  ["dark", tokens(theme.slice(theme.indexOf(':root[data-theme="dark"]')))],
] as const)("the %s palette", (_name, vars) => {
  const ground = color(vars, "term-bg", light);
  it.each(TEXTS)("--%s is readable on the terminal's ground", (name) => {
    expect(contrast(color(vars, name, light), ground)).toBeGreaterThanOrEqual(MIN_CONTRAST);
  });
  it("draws the cursor apart from the ground", () => {
    expect(contrast(color(vars, "term-cursor", light), ground)).toBeGreaterThanOrEqual(3);
  });
  it("gives find's marks as #RRGGBB, as xterm's search add-on asks", () => {
    for (const name of ["term-find", "term-find-cur"]) {
      let v = vars.get(name) ?? light.get(name);
      for (let n = 0; n < 4 && v?.startsWith("var(--"); n += 1) { const ref = v.slice(6, -1); v = vars.get(ref) ?? light.get(ref); }
      expect(v).toMatch(/^#[0-9a-f]{6}$/i);
    }
  });
});

describe("xterm's theme", () => {
  it("takes every token, and leaves out an absent one", () => {
    for (const t of TERM_TOKENS) expect(light.has(t)).toBe(true);
    const all = terminalTheme((t) => `#${t.length.toString(16).padStart(6, "0")}`);
    expect(Object.keys(all)).toHaveLength(23);
    expect(terminalTheme((t) => (t === "term-bg" ? "#000000" : ""))).toEqual({ background: "#000000", cursorAccent: "#000000" });
  });
});

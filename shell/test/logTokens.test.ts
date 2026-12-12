// The log widget's tokens (wiki: Log widget, "Light and dark"): every text colour and each of the
// sixteen ANSI colours at 4.5:1 or more on the log's ground, in the light palette (base.css) and
// the dark one (theme.css); and colours a program asks for by value made readable (contrast.ts).

import { describe, expect, it } from "vitest";
import base from "../src/styles/base.css?raw";
import theme from "../src/styles/theme.css?raw";
import { contrast, MIN_CONTRAST, parseColor, readableOn, type Rgb } from "../src/log/contrast";

/** The value of `--name` in `css`'s first block that defines it, `var(--x)` followed in `vars`. */
function tokens(css: string): Map<string, string> {
  const out = new Map<string, string>();
  for (const m of css.matchAll(/--([\w-]+):\s*([^;]+);/g)) {
    const [, name, value] = m;
    if (name && value && !out.has(name)) out.set(name, value.trim());
  }
  return out;
}

function color(vars: Map<string, string>, name: string, fallback?: Map<string, string>): Rgb {
  let v = vars.get(name) ?? fallback?.get(name);
  for (let n = 0; n < 4 && v?.startsWith("var(--"); n += 1) {
    const ref = v.slice(6, -1);
    v = vars.get(ref) ?? fallback?.get(ref);
  }
  const rgb = v === undefined ? null : parseColor(v);
  if (!rgb) throw new Error(`--${name} is not a colour: ${v ?? "absent"}`);
  return rgb;
}

const TEXTS = ["log-text", "log-muted", "log-num", ...Array.from({ length: 16 }, (_, i) => `log-ansi-${i}`)];

describe.each([
  ["light", tokens(base), undefined],
  ["dark", tokens(theme.slice(theme.indexOf(':root[data-theme="dark"]'))), tokens(base)],
] as const)("the %s palette", (_name, vars, fallback) => {
  const ground = color(vars, "log-ground", fallback);
  it.each(TEXTS)("--%s is readable on the ground", (name) => {
    expect(contrast(color(vars, name, fallback), ground)).toBeGreaterThanOrEqual(MIN_CONTRAST);
  });
});

describe("a colour asked by value", () => {
  it("is kept when readable, else moved to 4.5:1 keeping its hue", () => {
    const dark: Rgb = [31, 29, 26];
    const light: Rgb = [252, 251, 248];
    expect(readableOn([255, 255, 255], dark)).toEqual([255, 255, 255]);
    for (const c of [[0, 0, 128], [20, 20, 20], [128, 0, 0]] as Rgb[]) {
      const out = readableOn(c, dark);
      expect(contrast(out, dark)).toBeGreaterThanOrEqual(MIN_CONTRAST);
    }
    const yellow = readableOn([255, 255, 0], light);
    expect(contrast(yellow, light)).toBeGreaterThanOrEqual(MIN_CONTRAST);
    expect(yellow[0]).toBe(yellow[1]);
    expect(yellow[2]).toBe(0);
  });
});

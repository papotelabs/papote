// The colour tokens of the stylesheets, read as the tests of their contrast need them: the light
// palette (base.css's :root) and the dark one (theme.css's first dark block), a `var(--x)` followed.

import base from "../src/styles/base.css?raw";
import theme from "../src/styles/theme.css?raw";
import { parseColor, type Rgb } from "../src/log/contrast";

/** The value of `--name` in `css`'s first block that defines it. */
export function tokens(css: string): Map<string, string> {
  const out = new Map<string, string>();
  for (const m of css.matchAll(/--([\w-]+):\s*([^;]+);/g)) {
    const [, name, value] = m;
    if (name && value && !out.has(name)) out.set(name, value.trim());
  }
  return out;
}

/** The colour `--name` holds in `vars`, else in `fallback`, `var(--x)` followed. */
export function color(vars: Map<string, string>, name: string, fallback?: Map<string, string>): Rgb {
  let v = vars.get(name) ?? fallback?.get(name);
  for (let n = 0; n < 4 && v?.startsWith("var(--"); n += 1) {
    const ref = v.slice(6, -1);
    v = vars.get(ref) ?? fallback?.get(ref);
  }
  const rgb = v === undefined ? null : parseColor(v);
  if (!rgb) throw new Error(`--${name} is not a colour: ${v ?? "absent"}`);
  return rgb;
}

/** The two palettes: its name, its tokens and what it falls back on (dark on light). */
export const PALETTES = [
  ["light", tokens(base), undefined],
  ["dark", tokens(theme.slice(theme.indexOf(':root[data-theme="dark"]'))), tokens(base)],
] as const;

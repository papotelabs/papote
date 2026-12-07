// The theme tokens a view is told with `init` (`theme.tokens`, wiki: Remote rendering › Lifecycle):
// the page's colours as drawn now, so a view that must pick a colour by hand (an SVG it draws
// itself) follows light and dark without a copy of the palette. The chart components need none of
// it: they take a palette index or a tone and the shell paints.

import { CHART_PALETTE } from "@papote/plugin";

/** A token of the page as drawn now: the CSS variable `name`, or `fallback` when it is unset. */
function read(style: CSSStyleDeclaration, name: string, fallback: string): string {
  const value = style.getPropertyValue(name).trim();
  return value === "" ? fallback : value;
}

/**
 * The tokens for `mode`: `surface`, `surface2`, `text`, `muted`, `border`, `accent`, `success`,
 * `warning`, `danger`, `font`, and `chart1` to `chart8` (the categorical palette of the mode). Only
 * the palette outside a page (a test).
 */
export function themeTokens(mode: "light" | "dark"): Record<string, string> {
  const tokens: Record<string, string> = {};
  CHART_PALETTE[mode].forEach((color, i) => { tokens[`chart${String(i + 1)}`] = color; });
  if (typeof document === "undefined") return tokens;
  const root = getComputedStyle(document.documentElement);
  const dark = mode === "dark";
  tokens["surface"] = read(root, "--surface", dark ? "#211f1c" : "#ffffff");
  tokens["surface2"] = read(root, "--surface-2", dark ? "#2a2824" : "#f2efe9");
  tokens["text"] = read(root, "--text", dark ? "#ece8e1" : "#1f1d1a");
  tokens["muted"] = read(root, "--muted", dark ? "#a39d93" : "#6b665e");
  tokens["border"] = read(root, "--border-strong", dark ? "#4f4b44" : "#c9c2b6");
  tokens["accent"] = read(root, "--accent-text", dark ? "#e4dbf0" : "#3d32a8");
  tokens["success"] = read(root, "--run", dark ? "#3cc466" : "#2fae55");
  tokens["warning"] = read(root, "--review", dark ? "#d19a32" : "#b07a12");
  tokens["danger"] = read(root, "--need", dark ? "#ee6a40" : "#e0572e");
  tokens["font"] = getComputedStyle(document.body).fontFamily || "system-ui, sans-serif";
  return tokens;
}

// The toasts' ground (ui/frame/bellLook.ts's TOAST_BASE): `--raised` floats apart from the page
// (`--bg`) and the panes (`--surface`) in both palettes, and every text colour a toast draws on it,
// or on its hover step `--raised-2`, reads at WCAG AA (4.5:1), muted text included.

import { describe, expect, it } from "vitest";
import { contrast, MIN_CONTRAST } from "../src/log/contrast";
import { color, PALETTES } from "./cssTokens";

/** The words a toast holds: its title and text, muted lines, and its buttons' and notes' tones. */
const TEXTS = ["text", "text-2", "muted", "accent-text", "bad-text", "ok-text", "pending-text", "alt-text"];

describe.each(PALETTES)("a toast in the %s palette", (_name, vars, fallback) => {
  const raised = color(vars, "raised", fallback);

  it("has a ground of its own, apart from the page's and the panes'", () => {
    for (const under of ["bg", "surface"]) expect(contrast(raised, color(vars, under, fallback)), under).toBeGreaterThan(1.03);
    expect(contrast(color(vars, "raised-2", fallback), raised)).toBeGreaterThan(1.05);
  });

  it("draws its border and its draining bar apart from its ground", () => {
    expect(contrast(color(vars, "border-strong", fallback), raised)).toBeGreaterThan(1.4);
    expect(contrast(color(vars, "border-strong", fallback), color(vars, "raised-2", fallback))).toBeGreaterThan(1.3);
  });

  it.each(TEXTS)("reads --%s on its ground and its hover step", (name) => {
    for (const ground of ["raised", "raised-2"]) {
      expect(contrast(color(vars, name, fallback), color(vars, ground, fallback)), ground).toBeGreaterThanOrEqual(MIN_CONTRAST);
    }
  });
});

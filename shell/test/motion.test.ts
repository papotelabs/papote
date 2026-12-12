// Settings › Appearance › Animate panels: how the setting is stored and read, what it sets on
// <html>, and the panel durations it and reduced motion zero in base.css.

import { describe, expect, it } from "vitest";
import base from "../src/styles/base.css?raw";
import { PANEL_MOTION_KEY, cssTimeMs, panelMotionAttribute, parsePanelMotion } from "../src/state/motion";

describe("animate panels", () => {
  it("is on unless stored off", () => {
    expect(parsePanelMotion("off")).toBe(false);
    for (const v of [null, undefined, "", "on", "OFF", 0, false, {}]) expect(parsePanelMotion(v)).toBe(true);
    expect(PANEL_MOTION_KEY).toBe("papote.panel-motion");
  });

  it("marks <html> only when off", () => {
    expect(panelMotionAttribute(false)).toBe("off");
    expect(panelMotionAttribute(true)).toBeNull();
  });

  it("reads CSS times", () => {
    expect(cssTimeMs("180ms")).toBe(180);
    expect(cssTimeMs(" 0.2s ")).toBe(200);
    for (const v of ["0s", "0ms", "", "var(--dur-med)", "-5ms", "fast"]) expect(cssTimeMs(v)).toBe(0);
  });

  it("zeroes both durations when off, the size alone under reduced motion", () => {
    const flat = base.replace(/\s+/g, " ");
    expect(flat).toContain('--panel-dur: var(--dur-med);');
    expect(flat).toContain('--panel-fade: var(--dur-med);');
    expect(flat).toContain(':root[data-panel-motion="off"] { --panel-dur: 0s; --panel-fade: 0s; }');
    expect(flat).toContain("@media (prefers-reduced-motion: reduce) { :root { --panel-dur: 0s; } }");
  });
});

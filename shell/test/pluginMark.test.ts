// A plugin's mark (ui/brand/pluginLook.ts): a tile draws the logo image, else the mark, else the icon;
// a plugin's own agents carry the mark as a badge from 32 px (agentLook.test.ts has the rest of their
// look); and the first-party manifests' marks are well formed (the Rust side's limits: 16×16 box, 3 to
// 16 points per piece).

import { describe, expect, it } from "vitest";
import type { PluginMark } from "@bindings/PluginMark";
import { AVATAR_COLOURING_CHOICES } from "../src/ui/brand/avatarFace";
import { AVATAR_PAINT } from "../src/ui/brand/avatarLook";
import { pointsOf, showsBadge, tileKindOf } from "../src/ui/brand/pluginLook";

/** Every built-in plugin's manifest, as written, by path. */
const MANIFESTS = import.meta.glob<string>("../../plugins/*/plugin.json", { query: "?raw", import: "default", eager: true });

const MARK: PluginMark = { colouring: "honey", pieces: [{ tone: "ink", points: [[0, 0], [16, 0], [8, 16]] }] };

describe("tileKindOf", () => {
  it("prefers the logo image to the mark, and the mark to the icon", () => {
    expect(tileKindOf(true, MARK)).toBe("image");
    expect(tileKindOf(true, undefined)).toBe("image");
    expect(tileKindOf(false, MARK)).toBe("mark");
    expect(tileKindOf(false, undefined)).toBe("icon");
    expect(tileKindOf(false, null)).toBe("icon");
  });
});

describe("pointsOf", () => {
  it("writes the points attribute", () => {
    expect(pointsOf({ tone: "accent", points: [[0, 5], [6.5, 0], [16, 16]] })).toBe("0,5 6.5,0 16,16");
  });
});

describe("showsBadge", () => {
  it("starts at 32 px", () => {
    expect([16, 20, 24, 28].map(showsBadge)).toEqual([false, false, false, false]);
    expect([32, 40, 64].map(showsBadge)).toEqual([true, true, true]);
  });
});

describe("the first-party manifests' marks", () => {
  const PLUGINS = [
    ["browser", "lagoon"], ["claude", "papote"], ["dashboard", "sage"], ["diagrams", "iris"], ["docker", "lagoon"],
    ["files", "sage"], ["git", "sage"], ["mockups", "iris"], ["rust", "honey"], ["screenshot", "honey"],
    ["security", "fig"], ["typescript", "lagoon"], ["wiki", "fig"],
  ] as const;

  it.each(PLUGINS)("%s has a well formed mark in its colouring (%s)", (id, colouring) => {
    const manifest = JSON.parse(MANIFESTS[`../../plugins/${id}/plugin.json`] ?? "{}") as { icon?: string; mark?: PluginMark };
    expect(manifest.icon).toBeTypeOf("string");
    const mark = manifest.mark;
    expect(mark?.colouring).toBe(colouring);
    expect(AVATAR_COLOURING_CHOICES).toContain(mark?.colouring);
    expect(AVATAR_PAINT[colouring]).toBeDefined();
    expect(mark?.pieces.length).toBeGreaterThan(0);
    for (const piece of mark?.pieces ?? []) {
      expect(["ink", "accent", "ground"]).toContain(piece.tone);
      expect(piece.points.length).toBeGreaterThanOrEqual(3);
      expect(piece.points.length).toBeLessThanOrEqual(16);
      for (const [x, y] of piece.points) {
        expect(x).toBeGreaterThanOrEqual(0);
        expect(x).toBeLessThanOrEqual(16);
        expect(y).toBeGreaterThanOrEqual(0);
        expect(y).toBeLessThanOrEqual(16);
      }
    }
  });
});

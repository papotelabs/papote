// What a plugin's `mark` and a plugin agent's avatar draw (mockups plugin-avatars: "Plugin tiles" and
// "Plugin agent avatars"). A mark is flat tangram pieces in a 16×16 box, each in the colouring's ink,
// accent or ground; a plugin's tile draws it (PluginLogo.tsx), and an agent `<plugin>.<role>` whose
// plugin has a mark wears a bubble in that colouring with its role as a flat tangram glyph, and from
// 32 px the plugin's mark in a round badge. Pure (no Solid, no DOM), so it can be tested; the drawing
// is PluginMark.tsx's and Avatar.tsx's.

import type { MarkPiece } from "@bindings/MarkPiece";
import type { MarkTone } from "@bindings/MarkTone";
import type { PluginMark } from "@bindings/PluginMark";

/** What a plugin's tile shows, in this order: its `logo` image, else its `mark`, else its Lucide `icon`. */
export type TileKind = "image" | "mark" | "icon";

/** Which of the three a tile draws: an image once it is read, else the mark the plugin declares, else the icon. */
export function tileKindOf(hasImage: boolean, mark: PluginMark | null | undefined): TileKind {
  if (hasImage) return "image";
  return mark ? "mark" : "icon";
}

/** A piece's `points` attribute: "x,y x,y …". */
export function pointsOf(piece: MarkPiece): string {
  return piece.points.map(([x, y]) => `${x},${y}`).join(" ");
}

/** The CSS colour of a tone, from the `--av-*` variables an avatar paint class sets (avatarLook.ts AVATAR_PAINT). */
export const TONE_FILL: Readonly<Record<MarkTone, string>> = {
  ink: "var(--av-pair)",
  accent: "var(--av-pieces)",
  ground: "var(--av-tile)",
};

/** A role's glyph, in the mockup's tangram style (16×16 box, ink / accent / ground). */
function glyph(...pieces: readonly (readonly [MarkTone, string])[]): readonly MarkPiece[] {
  return pieces.map(([tone, points]) => ({
    tone,
    points: points.split(" ").map((p): [number, number] => {
      const [x = 0, y = 0] = p.split(",").map(Number);
      return [x, y];
    }),
  }));
}

/** The flat tangram glyph of each agent role (the last dotted part of an agent's name), whatever plugin lends it. */
export const ROLE_GLYPHS: Readonly<Record<string, readonly MarkPiece[]>> = {
  writer: glyph(["ink", "0,16 2.5,10.5 5.5,13.5"], ["accent", "3,10 6,13 14,5 11,2"], ["ink", "11.8,1.2 14.8,4.2 16,3 13,0"]),
  reviewer: glyph(["ink", "0,8 8,2 16,8"], ["ink", "0,8 16,8 8,14"], ["accent", "8,4.8 11,8 8,11.2 5,8"]),
  tester: glyph(["accent", "6,0 10,0 10,5 6,5"], ["ink", "6,5.5 10,5.5 16,16 0,16"], ["accent", "8,9.5 10.5,12 8,14.5 5.5,12"]),
  debugger: glyph(
    ["accent", "8,0 11.5,4 4.5,4"],
    ["ink", "4,5 7.5,5 7.5,16 4,16"],
    ["ink", "8.5,5 12,5 12,16 8.5,16"],
    ["accent", "0,5 3,7.5 0,10"],
    ["accent", "16,5 13,7.5 16,10"],
  ),
  designer: glyph(
    ["ink", "4,1 12,1 16,5.5 16,10 11.5,14.5 9,12 6,15 1,11 0,5.5"],
    ["accent", "5,3 7,5 5,7 3,5"],
    ["accent", "10,2 12,4 10,6 8,4"],
    ["accent", "12.5,6.5 14.5,8.5 12.5,10.5 10.5,8.5"],
  ),
  investigator: glyph(["ink", "7,0 14,7 7,14 0,7"], ["ground", "7,3.2 10.8,7 7,10.8 3.2,7"], ["accent", "11,12 12.5,10.5 16,14 14.5,15.5"]),
  engineer: glyph(["ink", "0,13 3,16 11,8 8,5"], ["accent", "12,0 16,4 12,8 8,4"], ["ground", "12,4 15.5,0.5 16,4.5"]),
};

/** The role of an agent `plugin.role` (or `role`): its last dotted part, lower-cased. */
export function roleOf(name: string): string {
  return name.slice(name.lastIndexOf(".") + 1).toLowerCase();
}

/** The glyph of an agent's role, or null for a role the shell has none for. Own keys only (`toString` is no role). */
export function roleGlyphOf(name: string): readonly MarkPiece[] | null {
  const role = roleOf(name);
  return Object.hasOwn(ROLE_GLYPHS, role) ? ROLE_GLYPHS[role] ?? null : null;
}

/** What an agent wears when its plugin lends a mark: the plugin's colouring, mark and the role's glyph (null: the Lucide role icon). */
export interface PluginAgentLook {
  readonly plugin: string;
  readonly mark: PluginMark;
  readonly glyph: readonly MarkPiece[] | null;
}

/** The plugins an agent's name can be resolved against: the workspace snapshot's (`PluginsSnapshot.plugins`). */
export type MarkedPlugins = Readonly<Record<string, { readonly mark?: PluginMark } | null | undefined>>;

/**
 * The look of an agent named `<plugin>.<role>` whose plugin is in `plugins` and has a mark; null
 * (today's hashed colouring and Lucide icon) for a name with no plugin part, a plugin not in the
 * workspace or without a mark, or when no plugins are known. The plugin is the part before the last dot.
 */
export function pluginAgentLookOf(name: string, plugins: MarkedPlugins | null | undefined): PluginAgentLook | null {
  const dot = name.lastIndexOf(".");
  if (dot <= 0 || !plugins) return null;
  const plugin = name.slice(0, dot);
  if (!Object.hasOwn(plugins, plugin)) return null;
  const mark = plugins[plugin]?.mark;
  return mark ? { plugin, mark, glyph: roleGlyphOf(name) } : null;
}

/** The plugin-mark badge shows from this size (px) up; below, the bubble is too small to carry it. */
export const BADGE_MIN_SIZE = 32;

/** Whether an avatar of `size` px carries the plugin-mark badge. */
export function showsBadge(size: number): boolean {
  return size >= BADGE_MIN_SIZE;
}

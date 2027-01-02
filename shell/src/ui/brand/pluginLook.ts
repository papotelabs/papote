// What a plugin's `mark` draws (mockups plugin-avatars: "Plugin tiles"). A mark is flat tangram pieces
// in a 16×16 box, each in the colouring's ink, accent or ground; a plugin's tile draws it (PluginLogo.tsx),
// and from 32 px a plugin's own agent carries it in a round badge (agentLook.ts decides). Pure (no
// Solid, no DOM), so it can be tested; the drawing is PluginMark.tsx's and Avatar.tsx's.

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

/** The plugin-mark badge shows from this size (px) up; below, the bubble is too small to carry it. */
export const BADGE_MIN_SIZE = 32;

/** Whether an avatar of `size` px carries the plugin-mark badge. */
export function showsBadge(size: number): boolean {
  return size >= BADGE_MIN_SIZE;
}

// The avatar maker left open, kept per workspace (state/kept.ts): the figure as arranged and its
// colouring, a draft written after the last move, removed when the dialog is saved or cancelled.
// A maker opened and left as it started is not kept. It never applies itself: it refills the dialog.

import type { AvatarPlace } from "@bindings/AvatarPlace";
import { isRecord } from "../../api/patch";
import { keptStore } from "../../state/kept";
import { AVATAR_COLOURING_CHOICES, type AvatarColouring } from "../brand/avatarFace";

/** A figure arranged in the maker. */
export interface MakerDraft {
  places: AvatarPlace[];
  colouring: AvatarColouring;
}

/** How far a piece may be placed, in board units either way: past it, the draft is not read back. */
const MAX_COORD = 1000;
const num = (v: unknown): v is number => typeof v === "number" && Number.isFinite(v) && Math.abs(v) <= MAX_COORD;

function readPlace(v: unknown): AvatarPlace | undefined {
  if (!isRecord(v) || !num(v.x) || !num(v.y) || !num(v.angle) || typeof v.mirrored !== "boolean") return undefined;
  return { x: v.x, y: v.y, angle: v.angle, mirrored: v.mirrored };
}

/** Reads a kept figure: seven pieces and a colouring offered; undefined for anything else. */
export function readMakerDraft(v: unknown): MakerDraft | undefined {
  if (!isRecord(v) || !Array.isArray(v.places) || v.places.length !== 7) return undefined;
  const colouring = AVATAR_COLOURING_CHOICES.find((c) => c === v.colouring);
  const places = v.places.map(readPlace);
  if (colouring === undefined || places.some((p) => p === undefined)) return undefined;
  return { places: places.filter((p) => p !== undefined), colouring };
}

/** The maker's figure per workspace; null: the maker is closed. */
export const makerDrafts = keptStore<MakerDraft | null>("settings.avatar.maker", null, readMakerDraft, { scope: "workspace", max: 20, draft: true });

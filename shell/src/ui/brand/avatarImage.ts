// The browser's half of an avatar image: decode the file picked, cut the square from its middle,
// draw it at most 256 px a side and encode it under the server's limit (avatarChoice.ts's rules).
// Re-encoding means only pixels are sent: an SVG or an animated GIF never reaches the server.

import type { WorkspaceAvatar as AvatarChoice } from "@bindings/WorkspaceAvatar";
import { centreSquare, encodeAvatar } from "./avatarChoice";

/** Why a file did not become an avatar. */
export type AvatarImageFailure = "unreadable" | "too-large";

/** The file as an image avatar, or why it is not one. */
export async function avatarFromFile(file: Blob): Promise<AvatarChoice | AvatarImageFailure> {
  let bitmap: ImageBitmap;
  try {
    bitmap = await createImageBitmap(file);
  } catch {
    return "unreadable";
  }
  try {
    const { sx, sy, side, out } = centreSquare(bitmap.width, bitmap.height);
    if (side <= 0) return "unreadable";
    const canvas = document.createElement("canvas");
    canvas.width = out;
    canvas.height = out;
    const ctx = canvas.getContext("2d");
    if (!ctx) return "unreadable";
    ctx.imageSmoothingQuality = "high";
    ctx.drawImage(bitmap, sx, sy, side, side, 0, 0, out, out);
    return encodeAvatar((mime, quality) => canvas.toDataURL(mime, quality)) ?? "too-large";
  } finally {
    bitmap.close();
  }
}

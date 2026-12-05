// The desktop route of `ui-capture` (wiki: Screenshot plugin, "4. Host capabilities in the app"):
// the Tauri app captures the monitor under the mouse (`capture_screen`) and hands its PNG over
// once, as raw bytes (`take_capture`). On a system whose screen it cannot capture it answers
// `unsupported`, and the caller falls back to the window (decision 3). The bytes are decoded with
// `createImageBitmap`, so the page's `img-src` (no `blob:`) is not involved.

import type { CaptureError } from "@bindings/CaptureError";
import type { CaptureInfo } from "@bindings/CaptureInfo";
import type { TauriBridge } from "../state/tauriBridge";
import { MAX_PIXELS, type Size } from "./area";

export type { TauriBridge };

/** A capture command's error as the app sends it, or null for anything else. */
export function captureErrorOf(value: unknown): CaptureError | null {
  if (typeof value !== "object" || value === null) return null;
  const v = value as Record<string, unknown>;
  const code = v.code;
  if (code !== "unsupported" && code !== "capture-failed" && code !== "gone" && code !== "refused") return null;
  return { code, message: typeof v.message === "string" ? v.message : code };
}

/** A `CaptureInfo` as the app sends it, or null. */
export function captureInfoOf(value: unknown): CaptureInfo | null {
  if (typeof value !== "object" || value === null) return null;
  const v = value as Record<string, unknown>;
  const { handle, width, height, scale } = v;
  if (typeof handle !== "string" || typeof width !== "number" || typeof height !== "number" || typeof scale !== "number") return null;
  return { handle, width, height, scale };
}

/** The app said this system's screen cannot be captured: take the window instead. */
export class ScreenUnsupported extends Error {}

/** A failed command, as an Error whose message is the app's sentence. */
function failure(error: unknown): Error {
  if (error instanceof ScreenUnsupported) return error;
  const e = captureErrorOf(error);
  if (e?.code === "unsupported") return new ScreenUnsupported(e.message);
  if (e !== null) return new Error(e.message);
  return error instanceof Error ? error : new Error(String(error));
}

/** Captures the screen under the mouse; throws `ScreenUnsupported` where it cannot be. */
export async function captureScreen(bridge: TauriBridge): Promise<CaptureInfo> {
  let answer: unknown;
  try {
    answer = await bridge.invoke<unknown>("capture_screen");
  } catch (error) {
    throw failure(error);
  }
  const info = captureInfoOf(answer);
  if (info === null) throw new Error("The desktop app answered a capture Papote cannot read.");
  return info;
}

/** The PNG of a held capture, once. */
export async function takeCapture(bridge: TauriBridge, handle: string): Promise<Blob> {
  let bytes: unknown;
  try {
    bytes = await bridge.invoke<unknown>("take_capture", { handle });
  } catch (error) {
    throw failure(error);
  }
  if (bytes instanceof ArrayBuffer) return new Blob([bytes], { type: "image/png" });
  if (ArrayBuffer.isView(bytes)) return new Blob([new Uint8Array(new Uint8Array(bytes.buffer, bytes.byteOffset, bytes.byteLength))], { type: "image/png" });
  throw new Error("The desktop app answered a capture Papote cannot read.");
}

/** The size to draw a picture of `size` at, scaled down to at most `max` pixels. */
export function cappedSize(size: Size, max: number = MAX_PIXELS): Size {
  const area = size.width * size.height;
  if (area <= max || area <= 0) return size;
  const k = Math.sqrt(max / area);
  return { width: Math.max(1, Math.floor(size.width * k)), height: Math.max(1, Math.floor(size.height * k)) };
}

/** A screen's picture, ready for the veil: the canvas and its pixels per CSS pixel. */
export interface ScreenPicture {
  picture: HTMLCanvasElement;
  density: number;
}

/** `png` on a canvas of its own, under the pixel cap. `scale`: the monitor's physical pixels per CSS pixel. */
export async function decodeScreen(png: Blob, scale: number): Promise<ScreenPicture> {
  const bitmap = await createImageBitmap(png);
  try {
    const size = cappedSize({ width: bitmap.width, height: bitmap.height });
    const canvas = document.createElement("canvas");
    canvas.width = size.width;
    canvas.height = size.height;
    const context = canvas.getContext("2d");
    if (context === null) throw new Error("no 2D canvas");
    context.drawImage(bitmap, 0, 0, size.width, size.height);
    const shrunk = bitmap.width > 0 ? size.width / bitmap.width : 1;
    const density = (Number.isFinite(scale) && scale > 0 ? scale : 1) * shrunk;
    return { picture: canvas, density };
  } finally {
    bitmap.close();
  }
}

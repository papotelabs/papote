// What goes out of a terminal (wiki: Terminal widget, "Input" and "The node"): xterm's input as
// bytes in pieces of at most 64 KiB, the zoom keys the widget keeps, and the node's props read
// with their ranges. Pure, so tested alone.

import { TERMINAL_FONT_SIZE, TERMINAL_INPUT_MAX_BYTES, TERMINAL_SCROLLBACK } from "@papote/plugin";

const encoder = new TextEncoder();

/** xterm's `onData` (UTF-16 text) as UTF-8 bytes. */
export function textBytes(text: string): Uint8Array {
  return encoder.encode(text);
}

/** xterm's `onBinary` (one byte per character, mouse reports in X10 mode) as bytes. */
export function binaryBytes(text: string): Uint8Array {
  const out = new Uint8Array(text.length);
  for (let i = 0; i < text.length; i += 1) out[i] = text.charCodeAt(i) & 0xff;
  return out;
}

/** `bytes` cut into pieces of at most `max` bytes, never inside a UTF-8 character. */
export function inputPieces(bytes: Uint8Array, max = TERMINAL_INPUT_MAX_BYTES): Uint8Array[] {
  if (bytes.length <= max) return [bytes];
  const out: Uint8Array[] = [];
  let at = 0;
  while (at < bytes.length) {
    let end = Math.min(at + max, bytes.length);
    // Step back over continuation bytes (10xxxxxx) so a character is not split.
    while (end < bytes.length && end > at + 1 && ((bytes[end] ?? 0) & 0xc0) === 0x80) end -= 1;
    out.push(bytes.subarray(at, end));
    at = end;
  }
  return out;
}

/** A zoom the keys ask for: Ctrl (or Cmd) `+`, `-`, `0` over the terminal. */
export type ZoomKey = { delta: number } | { reset: true };

export function zoomKeyOf(e: Pick<KeyboardEvent, "type" | "key" | "ctrlKey" | "metaKey" | "altKey" | "shiftKey">): ZoomKey | null {
  if (e.type !== "keydown" || !(e.ctrlKey || e.metaKey) || e.altKey) return null;
  if (e.key === "+" || e.key === "=") return { delta: 1 };
  if (e.key === "-" || e.key === "_") return { delta: -1 };
  if (e.key === "0" && !e.shiftKey) return { reset: true };
  return null;
}

/** F6 and Shift F6 leave the terminal, so a keyboard is never trapped in it. */
export function isLeaveKey(e: Pick<KeyboardEvent, "type" | "key" | "ctrlKey" | "metaKey" | "altKey">): boolean {
  return e.type === "keydown" && e.key === "F6" && !e.ctrlKey && !e.metaKey && !e.altKey;
}

const clamp = (n: number, min: number, max: number) => Math.min(max, Math.max(min, n));

/** `fontSize`, 8 to 32; the default for anything not a number. */
export function fontSizeOf(value: unknown): number {
  return typeof value === "number" && Number.isFinite(value) ? clamp(Math.round(value), TERMINAL_FONT_SIZE.min, TERMINAL_FONT_SIZE.max) : TERMINAL_FONT_SIZE.default;
}

/** `scrollback`, clamped to its range, never refused. */
export function scrollbackOf(value: unknown): number {
  return typeof value === "number" && Number.isFinite(value) ? clamp(Math.round(value), TERMINAL_SCROLLBACK.min, TERMINAL_SCROLLBACK.max) : TERMINAL_SCROLLBACK.default;
}

export function cursorStyleOf(value: unknown): "block" | "bar" | "underline" {
  return value === "bar" || value === "underline" ? value : "block";
}

/** A zoom applied to `size`, kept in range. */
export function zoomed(size: number, zoom: ZoomKey, base: number): number {
  return "reset" in zoom ? base : clamp(size + zoom.delta, TERMINAL_FONT_SIZE.min, TERMINAL_FONT_SIZE.max);
}

/** A `zoom` command's arguments; null when they are neither `{ delta }` nor `{ reset: true }`. */
export function zoomArgsOf(args: Record<string, unknown>): ZoomKey | null {
  if (args.reset === true) return { reset: true };
  const d = args.delta;
  return typeof d === "number" && Number.isFinite(d) && d !== 0 ? { delta: Math.trunc(d) || Math.sign(d) } : null;
}

/** Ctrl (or Cmd) Shift F opens find; plain Ctrl F stays the program's. */
export function isFindKey(e: Pick<KeyboardEvent, "type" | "key" | "ctrlKey" | "metaKey" | "altKey" | "shiftKey">): boolean {
  return e.type === "keydown" && (e.ctrlKey || e.metaKey) && e.shiftKey && !e.altKey && e.key.toLowerCase() === "f";
}

type ReservedKey = Pick<KeyboardEvent, "type" | "key" | "code" | "ctrlKey" | "metaKey" | "altKey" | "shiftKey">;
/** Ctrl (or Cmd) Shift and a letter, by its key or, on another layout, its place. */
const ctrlShift = (e: ReservedKey, letter: string) =>
  e.type === "keydown" && (e.ctrlKey || e.metaKey) && e.shiftKey && !e.altKey && (e.key.toLowerCase() === letter || e.code === `Key${letter.toUpperCase()}`);

/** Ctrl Shift C copies the selection; plain Ctrl C stays the program's interrupt. */
export function isCopyKey(e: ReservedKey): boolean {
  return ctrlShift(e, "c");
}

/** Ctrl Shift V pastes (through the browser's paste event); plain Ctrl V goes to the program. */
export function isPasteKey(e: ReservedKey): boolean {
  return ctrlShift(e, "v");
}

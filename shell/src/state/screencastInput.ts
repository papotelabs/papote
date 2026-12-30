// The input relay's pure parts (wiki: Browser plugin, piece 10): the person's pointer, wheel and
// keys over a drawn page, as the server's `screencast.mouse`, `.key` and `.text` take them. No
// DOM objects are needed: each function takes the few fields of the event it reads, so tests
// pass plain objects.
//
// **Points are the page's viewport CSS pixels.** The picture is drawn where screencastLayout.ts
// places it (whole from the top-left corner for the person's tabs; the box's width, centred and
// scrolled, for an agent's page); its shape is the page's (`deviceWidth` × `deviceHeight` of the
// frame's meta), so a point of the box maps to the page through that same placement, whatever
// the frame's pixel size. A point beside the picture is outside the page: nothing goes.

import type { BrowserFrameMeta } from "@bindings/BrowserFrameMeta";
import type { BrowserKeyKind } from "@bindings/BrowserKeyKind";
import type { BrowserModifier } from "@bindings/BrowserModifier";
import type { BrowserMouseKind } from "@bindings/BrowserMouseKind";
import type { BrowserRelayButton } from "@bindings/BrowserRelayButton";
import type { ScreencastKeyParams } from "@bindings/ScreencastKeyParams";
import type { ScreencastMouseParams } from "@bindings/ScreencastMouseParams";
import { layoutPage, pageSizeOf, type PictureFill } from "./screencastLayout";

/** The input params without `stream`, which the reader adds. */
export type MouseInput = Omit<ScreencastMouseParams, "stream">;
export type KeyInput = Omit<ScreencastKeyParams, "stream">;

/**
 * A string's code points: the server counts characters as Rust's `char`s, so its bounds are in
 * code points, not graphemes.
 */
const codePoints = (s: string): string[] => Array.from(s);

/** A page point, in its viewport's CSS pixels. */
export interface PagePoint {
  x: number;
  y: number;
}

/** The server's bound on one wheel turn, either axis (relay.rs, `MAX_WHEEL_DELTA`). */
export const MAX_WHEEL_DELTA = 10_000;
/** A wheel "line" in CSS pixels, as Chromium counts it. */
export const WHEEL_LINE = 40;
/** The server's bound on one `screencast.text` (relay.rs, `MAX_RELAY_TEXT`). */
export const MAX_RELAY_TEXT = 100_000;

/** How the box shows the picture: its fill (`fit` when absent) and how far it is scrolled down. */
export interface BoxView {
  fill?: PictureFill;
  scrollTop?: number;
}

/**
 * The page point under `(offsetX, offsetY)`, CSS pixels from the visible box's top-left corner,
 * for a `boxW` × `boxH` box (its client area, without a scrollbar) showing the frame of `meta` as
 * `view` says; `null` beside the picture or without one.
 */
export function pagePoint(meta: BrowserFrameMeta | null, boxW: number, boxH: number, offsetX: number, offsetY: number, view: BoxView = {}): PagePoint | null {
  const page = pageSizeOf(meta);
  const at = page && layoutPage(page, { width: boxW, height: boxH }, view.fill ?? "fit");
  if (!page || !at) return null;
  const x = (offsetX - at.x) / at.scale;
  const y = (offsetY + (view.scrollTop ?? 0) - at.y) / at.scale;
  if (!Number.isFinite(x) || !Number.isFinite(y) || x < 0 || y < 0 || x > page.width || y > page.height) return null;
  // Kept to two decimals: CDP takes fractions, and the wire stays short.
  return { x: Math.round(x * 100) / 100, y: Math.round(y * 100) / 100 };
}

/** The modifier keys an event holds, each once, in a stable order. */
export function modifiersOf(e: { altKey: boolean; ctrlKey: boolean; metaKey: boolean; shiftKey: boolean }): BrowserModifier[] {
  const held: BrowserModifier[] = [];
  if (e.altKey) held.push("Alt");
  if (e.ctrlKey) held.push("Control");
  if (e.metaKey) held.push("Meta");
  if (e.shiftKey) held.push("Shift");
  return held;
}

const BUTTONS: readonly BrowserRelayButton[] = ["left", "middle", "right", "back", "forward"];

/** `MouseEvent.button` as the relay names it; `undefined` for a button it does not know. */
export function buttonOf(button: number): BrowserRelayButton | undefined {
  // A whole number only: `BUTTONS["length"]` is 5, and an index past the list is undefined anyway.
  return Number.isInteger(button) ? BUTTONS[button] : undefined;
}

/** The fields of a mouse event the relay reads. */
export interface MouseLike {
  button: number;
  buttons: number;
  detail: number;
  altKey: boolean;
  ctrlKey: boolean;
  metaKey: boolean;
  shiftKey: boolean;
}

/** The mouse buttons of `MouseEvent.buttons`, lowest bit first. */
const HELD_BUTTONS: readonly (readonly [number, BrowserRelayButton])[] = [
  [1, "left"],
  [2, "right"],
  [4, "middle"],
  [8, "back"],
  [16, "forward"],
];

/** The lowest button down in a `buttons` mask, or undefined when none. */
function heldButton(buttons: number): BrowserRelayButton | undefined {
  return HELD_BUTTONS.find(([bit]) => (buttons & bit) !== 0)?.[1];
}

/** One mouse event as `screencast.mouse` takes it, at `at`; a down or up of an unknown button gives `null`. */
export function mouseInput(kind: Exclude<BrowserMouseKind, "wheel">, at: PagePoint, e: MouseLike): MouseInput | null {
  const input: MouseInput = { kind, x: at.x, y: at.y };
  const buttons = e.buttons & 31;
  if (buttons !== 0) input.buttons = buttons;
  const mods = modifiersOf(e);
  if (mods.length > 0) input.modifiers = mods;
  if (kind === "move") {
    // The button held, as CDP wants it for a drag: the lowest one down.
    const held = heldButton(buttons);
    if (held) input.button = held;
    return input;
  }
  const button = buttonOf(e.button);
  if (!button) return null;
  input.button = button;
  input.clickCount = Math.min(3, Math.max(1, e.detail || 1));
  return input;
}

/** The fields of a wheel event the relay reads. */
export interface WheelLike extends MouseLike {
  deltaX: number;
  deltaY: number;
  /** 0 pixels, 1 lines, 2 pages. */
  deltaMode: number;
}

/** CSS pixels in one wheel delta unit: a line, a page, or a pixel of a zoomed page. */
function wheelUnit(deltaMode: number, pageHeight: number, zoom: number): number {
  if (deltaMode === 1) return WHEEL_LINE;
  if (deltaMode === 2) return Number.isFinite(pageHeight) ? Math.max(1, pageHeight) : 1;
  return 1 / (zoom > 0 ? zoom : 1);
}

/** One wheel turn as `screencast.mouse` takes it, in CSS pixels; `null` for a turn of nothing. */
export function wheelInput(at: PagePoint, e: WheelLike, pageHeight: number, zoom = 1): MouseInput | null {
  const unit = wheelUnit(e.deltaMode, pageHeight, zoom);
  const clamp = (v: number) => Math.max(-MAX_WHEEL_DELTA, Math.min(MAX_WHEEL_DELTA, Math.round(v * unit * 100) / 100));
  const deltaX = Number.isFinite(e.deltaX) ? clamp(e.deltaX) : 0;
  const deltaY = Number.isFinite(e.deltaY) ? clamp(e.deltaY) : 0;
  if (deltaX === 0 && deltaY === 0) return null;
  const input: MouseInput = { kind: "wheel", x: at.x, y: at.y, deltaX, deltaY };
  const mods = modifiersOf(e);
  if (mods.length > 0) input.modifiers = mods;
  const buttons = e.buttons & 31;
  if (buttons !== 0) input.buttons = buttons;
  return input;
}

/** The fields of a key event the relay reads. */
export interface KeyLike {
  key: string;
  code: string;
  keyCode: number;
  location: number;
  repeat: boolean;
  isComposing: boolean;
  altKey: boolean;
  ctrlKey: boolean;
  metaKey: boolean;
  shiftKey: boolean;
}

/** What a key types: one character (a grapheme of at most 16), `"\r"` for Enter; nothing in a Control, Alt or Meta chord. */
export function keyText(e: KeyLike): string | undefined {
  // AltGr reports Control and Alt both on Windows: it types.
  const altGr = e.ctrlKey && e.altKey && !e.metaKey;
  if ((e.ctrlKey || e.altKey || e.metaKey) && !altGr) return undefined;
  if (e.key === "Enter") return "\r";
  // A printable key's `key` is the text itself: one grapheme, never a name such as "Tab".
  const chars = codePoints(e.key);
  if (chars.length === 0 || chars.length > 16) return undefined;
  if (chars.length > 1 && /^[A-Z][A-Za-z0-9]+$/.test(e.key)) return undefined;
  return e.key === "Dead" || e.key === "Unidentified" || e.key === "Process" ? undefined : e.key;
}

/**
 * One key event as `screencast.key` takes it; `null` for one the relay leaves alone: a key
 * pressed while an input method composes (its result comes as `screencast.text`), or a key
 * the shell keeps (F6, to leave the page by keyboard).
 */
export function keyInput(kind: Exclude<BrowserKeyKind, "char">, e: KeyLike): KeyInput | null {
  if (e.isComposing || e.key === "Process" || e.key === "" || codePoints(e.key).length > 64) return null;
  if (isLeaveKey(e)) return null;
  const input: KeyInput = { kind, key: e.key };
  if (e.code) input.code = e.code.slice(0, 64);
  if (Number.isInteger(e.keyCode) && e.keyCode > 0) input.keyCode = e.keyCode;
  if (e.location >= 1 && e.location <= 3) input.location = e.location;
  if (e.repeat) input.repeat = true;
  const mods = modifiersOf(e);
  if (mods.length > 0) input.modifiers = mods;
  if (kind === "down") {
    const text = keyText(e);
    if (text !== undefined) input.text = text;
  }
  return input;
}

/**
 * The key that leaves the page for the shell: F6 (Shift+F6 backwards), without Control, Alt or
 * Meta. Everything else, Tab included, goes to the page while it has the focus; F6 is a key the
 * relay refuses anyway (a browser shortcut, decision 15), so the page loses nothing.
 */
export function isLeaveKey(e: Pick<KeyLike, "key" | "ctrlKey" | "altKey" | "metaKey">): boolean {
  return e.key === "F6" && !e.ctrlKey && !e.altKey && !e.metaKey;
}

/** Text to insert (a paste, an input method's result), cut to the server's bound; `null` for none. */
export function textInput(text: string): string | null {
  if (text === "") return null;
  // A text of at most the bound in UTF-16 units has at most that many code points: no walk, no array of a paste's characters.
  if (text.length <= MAX_RELAY_TEXT) return text;
  let end = 0;
  let count = 0;
  for (const char of text) {
    if (count === MAX_RELAY_TEXT) break;
    end += char.length;
    count += 1;
  }
  return count === MAX_RELAY_TEXT && end < text.length ? text.slice(0, end) : text;
}

/**
 * The text an input method (IME) composed, from its `compositionend` event's `data`, as
 * `screencast.text` takes it; `null` when the composition was cancelled (empty `data`). The
 * keys pressed while it composed are not relayed (`keyInput`), so this is the only way the
 * result reaches the page.
 */
export function composedText(data: string | null | undefined): string | null {
  return textInput(data ?? "");
}

/**
 * The keys and mouse buttons sent down to the page and not yet up. A page that loses the box's
 * focus (Shift+F6, Alt-Tab, a click elsewhere) would otherwise keep them held: `releaseAll`
 * gives the matching "up" events. An up is only given for a down that was sent.
 */
export class HeldInput {
  private readonly keys = new Map<string, KeyInput>();
  private readonly buttons = new Map<string, MouseInput>();

  /** Notes a key down that was sent. */
  keyDown(input: KeyInput): void {
    this.keys.set(input.code ?? input.key, input);
  }

  /** Whether a key up should be sent: true when its down was; forgets the key. */
  keyUp(input: KeyInput): boolean {
    return this.keys.delete(input.code ?? input.key);
  }

  /** Notes a mouse button down that was sent. */
  mouseDown(input: MouseInput): void {
    if (input.button) this.buttons.set(input.button, input);
  }

  /** The held down of the button an up is for (its point, for an up beside the picture); forgets it. */
  mouseUp(button: BrowserRelayButton): MouseInput | undefined {
    const down = this.buttons.get(button);
    this.buttons.delete(button);
    return down;
  }

  /** The "up" events for everything still held; forgets it all. */
  releaseAll(): { keys: KeyInput[]; mouse: MouseInput[] } {
    const keys = [...this.keys.values()].map((down): KeyInput => {
      const up: KeyInput = { kind: "up", key: down.key };
      if (down.code) up.code = down.code;
      if (down.keyCode) up.keyCode = down.keyCode;
      if (down.location) up.location = down.location;
      return up;
    });
    const mouse = [...this.buttons.values()].map((down): MouseInput => {
      const up: MouseInput = { kind: "up", x: down.x, y: down.y };
      if (down.button) up.button = down.button;
      up.clickCount = 1;
      return up;
    });
    this.keys.clear();
    this.buttons.clear();
    return { keys, mouse };
  }
}

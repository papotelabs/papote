// Which of a node's `keys` a key press is (wiki: Remote rendering, "Menus, keys and focus"; the
// syntax of Plugin manifest, "Keys and focus scopes"): `Mod+Enter`, `Ctrl+Shift+F`, `F2`,
// `Shift+F3`. `Mod` is Ctrl, ⌘ on macOS. No chords. `Mod+K` and `Mod+,` stay the shell's: a
// node that asks for them never gets them. Pure, so it is tested without a page.

import type { Mods } from "@papote/plugin";

export interface KeyPress {
  key: string;
  code: string;
  ctrlKey: boolean;
  shiftKey: boolean;
  altKey: boolean;
  metaKey: boolean;
}

interface KeySpec extends Mods {
  /** The key, lower case: `enter`, `f2`, `a`, ` ` for Space. */
  key: string;
}

/** Other names a view may write for a key, as the browser's `KeyboardEvent.key` names it. */
const ALIASES: Record<string, string> = {
  esc: "escape",
  del: "delete",
  ins: "insert",
  return: "enter",
  space: " ",
  spacebar: " ",
  up: "arrowup",
  down: "arrowdown",
  left: "arrowleft",
  right: "arrowright",
  pgup: "pageup",
  pgdn: "pagedown",
  plus: "+",
};

/** Reads one entry; null when it is not a key (empty, two keys, an unknown modifier). */
export function parseKey(entry: string, mac: boolean): KeySpec | null {
  const parts = entry.split("+").map((p) => p.trim());
  const name = parts.pop()?.toLowerCase() ?? "";
  if (name === "") return null;
  const spec: KeySpec = { key: ALIASES[name] ?? name, ctrl: false, shift: false, alt: false, meta: false };
  for (const part of parts) {
    switch (part.toLowerCase()) {
      case "mod":
        if (mac) spec.meta = true;
        else spec.ctrl = true;
        break;
      case "ctrl":
      case "control":
        spec.ctrl = true;
        break;
      case "shift":
        spec.shift = true;
        break;
      case "alt":
      case "option":
        spec.alt = true;
        break;
      case "meta":
      case "cmd":
      case "command":
        spec.meta = true;
        break;
      default:
        return null;
    }
  }
  return spec;
}

/** Whether `spec` is one the shell keeps for itself: the palette (`Mod+K`) and Settings (`Mod+,`). */
function reserved(spec: KeySpec, mac: boolean): boolean {
  const mod = mac ? spec.meta && !spec.ctrl : spec.ctrl && !spec.meta;
  return mod && !spec.alt && !spec.shift && (spec.key === "k" || spec.key === ",");
}

/** The key a press names: by `key`, and for a letter or digit by its place (Shift+1 types `!`). */
function sameKey(spec: KeySpec, press: KeyPress): boolean {
  if (press.key.toLowerCase() === spec.key) return true;
  if (/^[a-z]$/.test(spec.key)) return press.code === `Key${spec.key.toUpperCase()}`;
  if (/^\d$/.test(spec.key)) return press.code === `Digit${spec.key}`;
  return false;
}

/** The entry of `keys` (a prop: anything) that `press` is, as the view wrote it; null for none. */
export function matchKeys(keys: unknown, press: KeyPress, mac: boolean): string | null {
  if (!Array.isArray(keys)) return null;
  for (const entry of keys) {
    if (typeof entry !== "string") continue;
    const spec = parseKey(entry, mac);
    if (!spec || reserved(spec, mac)) continue;
    if (
      spec.ctrl === press.ctrlKey &&
      spec.shift === press.shiftKey &&
      spec.alt === press.altKey &&
      spec.meta === press.metaKey &&
      sameKey(spec, press)
    ) {
      return entry;
    }
  }
  return null;
}

/** The modifiers of a press, as a `key` event carries them. */
export function modsOf(press: KeyPress): Mods {
  return { ctrl: press.ctrlKey, shift: press.shiftKey, alt: press.altKey, meta: press.metaKey };
}

/** Whether the shell runs on macOS (where `Mod` is ⌘). */
export function onMac(): boolean {
  return typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.userAgent);
}

/** The arrow keys, drawn as arrows on every OS. */
const ARROWS: Record<string, string> = { arrowleft: "←", arrowright: "→", arrowup: "↑", arrowdown: "↓" };

/**
 * A key as menus and the palette show it, for the OS: `Mod+Shift+P` is `Ctrl Shift P` on
 * Windows and Linux and `⌘ ⇧ P` on macOS. Display only; the binding stays as written.
 */
export function keyLabel(entry: string, mac: boolean): string {
  const modifiers: Record<string, string> = mac
    ? { mod: "⌘", ctrl: "⌃", control: "⌃", shift: "⇧", alt: "⌥", option: "⌥", meta: "⌘" }
    : { mod: "Ctrl", ctrl: "Ctrl", control: "Ctrl", shift: "Shift", alt: "Alt", option: "Alt", meta: "Win" };
  const names = { ...modifiers, ...ARROWS };
  return entry
    .split("+")
    .map((p) => p.trim())
    .filter((p) => p !== "")
    .map((p) => names[p.toLowerCase()] ?? (p.length === 1 ? p.toUpperCase() : p))
    .join(" ");
}

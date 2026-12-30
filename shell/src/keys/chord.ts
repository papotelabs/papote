// One key binding, written one way (wiki: Plugin manifest, "Keys and focus scopes", and its As
// built): modifiers in `Mod`, `Ctrl`, `Alt`, `Shift` order, a letter upper-cased, `Escape` as
// `Esc`, as the core stores them (`crates/papote-core/src/plugin/keys.rs`). `Mod` is Ctrl on
// Windows and Linux, ⌘ on macOS, so `Ctrl+K` and `Mod+K` are one key there: `physical` says
// which keys of the keyboard a binding is. Pure, so it is tested without a page.

/** The modifiers, in the order a canonical binding writes them. */
const MODIFIERS = ["Mod", "Ctrl", "Alt", "Shift"] as const;
type Modifier = (typeof MODIFIERS)[number];

/** Named keys besides letters, digits, `F1`–`F24` and punctuation, as the core names them. */
const NAMED = [
  "Enter", "Esc", "Tab", "Space", "Backspace", "Delete", "Insert", "Home", "End", "PageUp", "PageDown",
  "ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", "ContextMenu",
] as const;

/** Punctuation that may stand alone after the modifiers. */
const PUNCTUATION = ",./;'[]\\-=`";

/** The keys the core keeps when `keys.list` has not answered yet (`RESERVED_KEYS`). */
export const DEFAULT_RESERVED: readonly string[] = ["Mod+K", "Ctrl+K", "Mod+,", "Ctrl+,", "Esc"];

function namedKey(key: string): string | null {
  if (key.length === 1) {
    if (/^[a-z0-9]$/i.test(key)) return key.toUpperCase();
    return PUNCTUATION.includes(key) ? key : null;
  }
  const lower = key.toLowerCase();
  if (lower === "escape" || lower === "esc") return "Esc";
  const named = NAMED.find((n) => n.toLowerCase() === lower);
  if (named) return named;
  const f = /^f(\d{1,2})$/.exec(lower);
  if (f?.[1] !== undefined) {
    const n = Number(f[1]);
    return n >= 1 && n <= 24 ? `F${n}` : null;
  }
  return null;
}

/** `binding` in canonical form, or null when it is not a key (empty, unknown modifier, a modifier twice). */
export function canonical(binding: string): string | null {
  // A manifest is untrusted: a key that is no text is no key.
  if (typeof (binding as unknown) !== "string") return null;
  const parts = binding.split("+").map((p) => p.trim());
  const last = parts.pop();
  if (last === undefined || last === "") return null;
  const key = namedKey(last);
  if (key === null) return null;
  const mods = new Set<Modifier>();
  for (const part of parts) {
    const mod = MODIFIERS.find((m) => m.toLowerCase() === part.toLowerCase());
    if (!mod || mods.has(mod)) return null;
    mods.add(mod);
  }
  return [...MODIFIERS.filter((m) => mods.has(m)), key].join("+");
}

/**
 * The keys of the keyboard a canonical binding is on this OS, as one string: `Mod` becomes Ctrl
 * (⌘ on macOS), so `Ctrl+K` and `Mod+K` compare equal on Windows. Null for a malformed binding.
 */
export function physical(binding: string, mac: boolean): string | null {
  const c = canonical(binding);
  if (c === null) return null;
  const parts = c.split("+");
  const key = parts.pop() ?? "";
  const has = (m: Modifier) => parts.includes(m);
  const ctrl = has("Ctrl") || (has("Mod") && !mac);
  const meta = has("Mod") && mac;
  return [ctrl ? "ctrl" : "", meta ? "meta" : "", has("Alt") ? "alt" : "", has("Shift") ? "shift" : "", key].filter((p) => p !== "").join("+");
}

/** Whether two bindings are the same keys on this OS. */
export function sameKeys(a: string, b: string, mac: boolean): boolean {
  const pa = physical(a, mac);
  return pa !== null && pa === physical(b, mac);
}

/** Whether `binding` is one of `reserved` (the core's keys) on this OS. */
export function isReserved(binding: string, reserved: readonly string[], mac: boolean): boolean {
  return reserved.some((r) => sameKeys(binding, r, mac));
}

/** What a key event's `code` is, for keys a layout may move (letters, digits, punctuation). */
const BY_CODE: Record<string, string> = {
  Comma: ",", Period: ".", Slash: "/", Semicolon: ";", Quote: "'", BracketLeft: "[", BracketRight: "]",
  Backslash: "\\", Minus: "-", Equal: "=", Backquote: "`", Space: "Space", NumpadEnter: "Enter",
};

/** What a key event says, the fields read here. */
export interface Press {
  key: string;
  code: string;
  ctrlKey: boolean;
  shiftKey: boolean;
  altKey: boolean;
  metaKey: boolean;
  /** A KeyboardEvent's: `AltGraph` says AltGr is down (Windows also sets ctrlKey and altKey for it). */
  getModifierState?: (key: string) => boolean;
}

/** Keys that are only a modifier or no key at all: a binding never ends on one. */
const NOT_A_KEY = new Set(["Shift", "Control", "Alt", "AltGraph", "Meta", "OS", "CapsLock", "NumLock", "ScrollLock", "Fn", "Dead", "Unidentified", "Process"]);

/** The key a press is on: a letter or digit by its place, a layout-moved key by its code, else by its name. */
function keyOfPress(press: Press): string | null {
  // A synthetic event (browser autofill, an extension) may have no `key` or `code` at all.
  const code = stringOf(press.code);
  const letter = /^Key([A-Z])$/.exec(code);
  if (letter?.[1] !== undefined) return letter[1];
  const digit = /^(?:Digit|Numpad)(\d)$/.exec(code);
  if (digit?.[1] !== undefined) return digit[1];
  // Own keys only: a `code` named `constructor` or `toString` is no key.
  if (Object.hasOwn(BY_CODE, code)) return BY_CODE[code] ?? null;
  const key = stringOf(press.key);
  return namedKey(key === " " ? "Space" : key);
}

const stringOf = (value: unknown): string => (typeof value === "string" ? value : "");

/**
 * AltGr typing a character other than its key's own (`@` on AltGr+Q, `€` on AltGr+E): text, not
 * `Mod+Alt+Q`. A Ctrl+Alt press whose key types its own letter is still a binding.
 */
function typesWithAltGraph(press: Press, key: string): boolean {
  if (press.getModifierState?.("AltGraph") !== true) return false;
  const typed = stringOf(press.key);
  // One character (one code point): a named key (`Enter`, `F4`) is longer.
  const first = typed.codePointAt(0) ?? 0;
  const oneCharacter = typed.length === (first > 0xffff ? 2 : 1);
  return oneCharacter && typed.toUpperCase() !== key;
}

/**
 * The canonical binding a key press is, or null for a lone modifier or a key no binding can
 * name. A letter or digit is read by its place (`KeyA`, `Digit1`), so Shift+1 is `Shift+1`
 * whatever it types; the primary modifier (Ctrl, ⌘ on macOS) is written `Mod`. The Windows
 * key is no modifier here: a press with it is no binding.
 */
export function pressBinding(press: Press, mac: boolean): string | null {
  if (NOT_A_KEY.has(press.key)) return null;
  const key = keyOfPress(press);
  if (key === null || typesWithAltGraph(press, key)) return null;
  if (!mac && press.metaKey) return null;
  const mods: string[] = [];
  if (mac ? press.metaKey : press.ctrlKey) mods.push("Mod");
  if (mac && press.ctrlKey) mods.push("Ctrl");
  if (press.altKey) mods.push("Alt");
  if (press.shiftKey) mods.push("Shift");
  return [...mods, key].join("+");
}

/**
 * Whether a canonical binding is a key that types one character in a field: a letter, a digit or
 * punctuation, with Shift at most. `Space`, `Enter`, the arrows and the F keys are not.
 */
export function typesCharacter(binding: string): boolean {
  const parts = binding.split("+");
  const key = parts.pop() ?? "";
  return key.length === 1 && parts.every((p) => p === "Shift");
}

/** Whether a binding has a modifier that lets it fire from a text field (`Mod`, `Ctrl` or `Alt`). */
export function firesInText(binding: string): boolean {
  const parts = binding.split("+");
  parts.pop();
  return parts.some((p) => p === "Mod" || p === "Ctrl" || p === "Alt");
}

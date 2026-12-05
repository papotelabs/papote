// The keymap (wiki: Plugin manifest, "Keys and focus scopes"): every command with its scope and
// its keys, the person's overrides from `keys.list` over the defaults, which command a key fires
// where focus is, and which keys two commands share in one scope. Pure, so it is tested without
// a page; state/keymap.ts holds the live store and the listener.

import type { KeyBinding } from "@bindings/KeyBinding";
import { canonical, firesInText, physical } from "./chord";

/** The owner of the core's own commands (`keys.*`'s `owner`). */
export const PAPOTE = "papote";

/** A command the keymap knows: the shell's own or a plugin's `shell.command`. */
export interface KeyCommandDef {
  /** `papote` or the plugin's id. */
  owner: string;
  /** The owner's name as the person reads it. */
  ownerName: string;
  /** The bare id. */
  id: string;
  title: string;
  icon?: string;
  /** `global`, `palette`, `editor`, `list` or `<plugin>.<name>`. */
  scope: string;
  group?: string;
  /** The default keys, canonical; malformed ones left out. */
  defaults: string[];
  /** One of the core's reserved keys: drawn locked, never rebound. */
  locked: boolean;
  /** Listed in the Ctrl K palette. */
  palette: boolean;
  /**
   * A plugin command whose keys also work while Papote is not in front (`global: true`, in the
   * desktop app): marked **System-wide** on the shortcuts page. Absent for the others.
   */
  global?: boolean;
  /**
   * Never fires with focus in a text field, whatever its key: Back and Forward, whose Alt+← and
   * Alt+→ move by word there on macOS. Absent for the others.
   */
  outsideText?: boolean;
}

/** `<owner>.<id>`: one command, as the page and the palette name it (an owner has no dot). */
export function commandKey(owner: string, id: string): string {
  return `${owner}.${id}`;
}

/** A manifest's keys, canonical, malformed ones dropped. */
export function canonicalList(keys: readonly string[]): string[] {
  const out: string[] = [];
  for (const k of keys) {
    const c = canonical(k);
    if (c !== null && !out.includes(c)) out.push(c);
  }
  return out;
}

/** The person's overrides by command key. */
export type Overrides = ReadonlyMap<string, readonly string[]>;

export function overridesOf(bindings: readonly KeyBinding[]): Map<string, readonly string[]> {
  return new Map(bindings.map((b) => [commandKey(b.owner, b.command), b.keys]));
}

/** A command's keys now: the person's when set (maybe none), else its defaults. */
export function keysOf(def: KeyCommandDef, overrides: Overrides): readonly string[] {
  if (def.locked) return def.defaults;
  return overrides.get(commandKey(def.owner, def.id)) ?? def.defaults;
}

/** The scopes focus is in, innermost first, ending with `global`: read from `data-key-scope`. */
export function scopeChain(from: Element | null): string[] {
  const chain: string[] = [];
  for (let el = from; el; el = el.parentElement) {
    const scope = el instanceof HTMLElement || el instanceof SVGElement ? el.dataset.keyScope : undefined;
    if (scope !== undefined && scope !== "" && !chain.includes(scope)) chain.push(scope);
  }
  if (!chain.includes("global")) chain.push("global");
  return chain;
}

/**
 * The command `press` (a canonical binding) fires with focus in `chain`: the innermost scope that
 * has a command for it wins, and in one scope the first command listed (the core's, then the
 * plugins in the order they were added). In a text field only keys with `Mod`, `Ctrl` or `Alt`
 * fire, so typing never runs a command, and never an `outsideText` command. Locked commands are
 * the shell's to handle: never here.
 */
export function resolveKey(
  defs: readonly KeyCommandDef[],
  overrides: Overrides,
  chain: readonly string[],
  press: string,
  inText: boolean,
  mac: boolean,
): KeyCommandDef | null {
  if (inText && !firesInText(press)) return null;
  const pressed = physical(press, mac);
  if (pressed === null) return null;
  for (const scope of chain) {
    for (const def of defs) {
      if (def.locked || def.scope !== scope || (inText && def.outsideText === true)) continue;
      if (keysOf(def, overrides).some((k) => physical(k, mac) === pressed)) return def;
    }
  }
  return null;
}

/**
 * The browser's own Back and Forward keys, which leave the page even from a text field: Alt+←
 * and Alt+→ on Windows and Linux (Chrome, Edge, WebView2); ⌘[ and ⌘] on macOS, where Option+←
 * moves by word and ⌘← to the line's start in a field, so neither is history there.
 */
const BROWSER_HISTORY_KEYS = { mac: ["Mod+[", "Mod+]"], other: ["Alt+ArrowLeft", "Alt+ArrowRight"] } as const;

/**
 * Whether `press`, with focus in a text field, is to be kept from the browser: one of the
 * browser's history keys on this OS that an `outsideText` command (Back, Forward) is bound to
 * now. The command does not fire there, but the browser must not go back either; a key the
 * person moved Back off is freed, and a word move (Option+← on macOS) is never one of these.
 */
export function blocksInText(defs: readonly KeyCommandDef[], overrides: Overrides, press: string, mac: boolean): boolean {
  const pressed = physical(press, mac);
  if (pressed === null) return false;
  const browser = mac ? BROWSER_HISTORY_KEYS.mac : BROWSER_HISTORY_KEYS.other;
  if (!browser.some((k) => physical(k, mac) === pressed)) return false;
  return defs.some((d) => d.outsideText === true && !d.locked && keysOf(d, overrides).some((k) => physical(k, mac) === pressed));
}

/** One key a command shares with others in its scope. */
export interface Conflict {
  /** The key, as the command has it. */
  key: string;
  /** The other commands on it, in list order. */
  others: KeyCommandDef[];
  /** The command that fires on it: the first listed. */
  winner: KeyCommandDef;
}

/** For each command key, the keys it shares with another command in the same scope. */
export function conflictsOf(defs: readonly KeyCommandDef[], overrides: Overrides, mac: boolean): Map<string, Conflict[]> {
  const byKey = new Map<string, { key: string; def: KeyCommandDef }[]>();
  for (const def of defs) {
    for (const key of keysOf(def, overrides)) {
      const p = physical(key, mac);
      if (p === null) continue;
      const slot = `${def.scope}\n${p}`;
      const list = byKey.get(slot) ?? [];
      list.push({ key, def });
      byKey.set(slot, list);
    }
  }
  const out = new Map<string, Conflict[]>();
  for (const list of byKey.values()) {
    if (list.length < 2) continue;
    const winner = list[0]?.def;
    if (!winner) continue;
    for (const { key, def } of list) {
      const id = commandKey(def.owner, def.id);
      const others = list.filter((o) => o.def !== def).map((o) => o.def);
      out.set(id, [...(out.get(id) ?? []), { key, others, winner }]);
    }
  }
  return out;
}

/** The commands other than `self` that have `key` in `scope`, in list order. */
export function holdersOf(
  defs: readonly KeyCommandDef[],
  overrides: Overrides,
  self: KeyCommandDef,
  key: string,
  mac: boolean,
): KeyCommandDef[] {
  const p = physical(key, mac);
  if (p === null) return [];
  return defs.filter((d) => d !== self && d.scope === self.scope && keysOf(d, overrides).some((k) => physical(k, mac) === p));
}

/**
 * The `keys.set` that gives `key` to `self` alone: its keys become `[key]`, and with `replace`
 * each holder in its scope loses that key (a **Replace**), all in one change.
 */
export function bindChange(
  defs: readonly KeyCommandDef[],
  overrides: Overrides,
  self: KeyCommandDef,
  key: string | null,
  mac: boolean,
): KeyBinding[] {
  const change: KeyBinding[] = [{ owner: self.owner, command: self.id, keys: key === null ? [] : [key] }];
  if (key === null) return change;
  const p = physical(key, mac);
  for (const other of holdersOf(defs, overrides, self, key, mac)) {
    change.push({ owner: other.owner, command: other.id, keys: keysOf(other, overrides).filter((k) => physical(k, mac) !== p) });
  }
  return change;
}

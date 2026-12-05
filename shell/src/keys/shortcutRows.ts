// What Settings › Keyboard shortcuts lists (wiki: Plugin manifest, "Keys and focus scopes"; mockup
// files/keyboard-shortcuts.html): every command grouped by owner, Papote first, with its keys, who
// set them and what it shares; the person's bindings whose command is gone; the search and the
// filter chips; and what a key pressed while recording means. Pure, so it is tested without a page.

import type { KeyBinding } from "@bindings/KeyBinding";
import { isReserved, sameKeys } from "./chord";
import { PAPOTE, commandKey, conflictsOf, holdersOf, keysOf, type Conflict, type KeyCommandDef, type Overrides } from "./keymap";

export type ShortcutFilter = "all" | "yours" | "conflicts";

export interface ShortcutRow {
  def: KeyCommandDef;
  /** `<owner>.<id>`. */
  key: string;
  keys: readonly string[];
  /** The person set its keys (maybe none). */
  yours: boolean;
  conflicts: Conflict[];
}

export interface OwnerGroup {
  owner: string;
  name: string;
  rows: ShortcutRow[];
  /** How many of the owner's commands the person set, whatever the filter shows. */
  yours: number;
}

export interface ShortcutList {
  groups: OwnerGroup[];
  /** The person's bindings whose command is not here (the plugin was removed): kept, dimmed. */
  gone: KeyBinding[];
  counts: { all: number; yours: number; conflicts: number };
}

const fold = (s: string) => s.normalize("NFD").replace(/\p{M}/gu, "").toLocaleLowerCase();

/** The tokens a binding is searched by: `Mod+Shift+F` is "mod", "shift", "f" and its label's ("ctrl" or "⌘"). */
function keyTokens(binding: string, label: (k: string) => string): Set<string> {
  return new Set(fold(`${binding.replaceAll("+", " ")} ${label(binding)}`).split(/\s+/));
}

/** Modifier names a query may hold: then it is a key, searched by whole tokens. */
const MODIFIER_WORDS = new Set(["mod", "ctrl", "control", "alt", "option", "shift", "cmd", "command", "meta", "⌘", "⌃", "⌥", "⇧"]);

/**
 * Whether the row matches the query: a query holding a modifier name ("ctrl shift f") is a key,
 * found when one of the row's keys has every word as a whole token; any other query is found
 * when every word is in the title, the id or the owner's name.
 */
function matches(row: ShortcutRow, words: readonly string[], label: (k: string) => string): boolean {
  if (words.length === 0) return true;
  if (words.some((w) => MODIFIER_WORDS.has(w))) {
    return row.keys.some((k) => {
      const tokens = keyTokens(k, label);
      return words.every((w) => tokens.has(w));
    });
  }
  const d = row.def;
  const hay = `${fold(d.title)} ${fold(row.key)} ${fold(d.ownerName)}`;
  return words.every((w) => hay.includes(w));
}

/** The group of `def`'s owner, made when it is the owner's first row. */
function groupOf(byOwner: Map<string, OwnerGroup>, def: KeyCommandDef): OwnerGroup {
  let group = byOwner.get(def.owner);
  if (!group) {
    group = { owner: def.owner, name: def.ownerName, rows: [], yours: 0 };
    byOwner.set(def.owner, group);
  }
  return group;
}

/** Whether `row` is one the filter shows. */
function passesFilter(filter: ShortcutFilter, row: ShortcutRow): boolean {
  if (filter === "all") return true;
  return filter === "yours" ? row.yours : row.conflicts.length > 0;
}

/**
 * The page's list: Papote's commands, then each plugin's in list order (the order the plugins were
 * added), filtered by `query` and `filter`. A query word is a whole token of the keys or a part of
 * the title or id: `ctrl+shift+f` is split on `+` as typed.
 */
export function shortcutList(
  defs: readonly KeyCommandDef[],
  bindings: readonly KeyBinding[],
  overrides: Overrides,
  query: string,
  filter: ShortcutFilter,
  mac: boolean,
  label: (k: string) => string,
): ShortcutList {
  const conflicts = conflictsOf(defs.filter((d) => !d.locked), overrides, mac);
  const words = fold(query.replaceAll("+", " ")).split(/\s+/).filter((w) => w !== "");
  const byOwner = new Map<string, OwnerGroup>();
  const counts = { all: 0, yours: 0, conflicts: 0 };
  const known = new Set<string>();
  for (const def of defs) {
    const key = commandKey(def.owner, def.id);
    if (known.has(key)) continue;
    known.add(key);
    const row: ShortcutRow = { def, key, keys: keysOf(def, overrides), yours: !def.locked && overrides.has(key), conflicts: conflicts.get(key) ?? [] };
    const group = groupOf(byOwner, def);
    counts.all += 1;
    if (row.yours) {
      counts.yours += 1;
      group.yours += 1;
    }
    if (row.conflicts.length > 0) counts.conflicts += 1;
    if (passesFilter(filter, row) && matches(row, words, label)) group.rows.push(row);
  }
  const groups = [...byOwner.values()].sort((a, b) => Number(a.owner !== PAPOTE) - Number(b.owner !== PAPOTE));
  const gone = filter === "conflicts" ? [] : bindings.filter((b) => !known.has(commandKey(b.owner, b.command)));
  counts.yours += bindings.filter((b) => !known.has(commandKey(b.owner, b.command))).length;
  return { groups: groups.filter((g) => g.rows.length > 0), gone, counts };
}

/** What a key pressed while recording means. */
export type Recorded =
  | { kind: "cancel" }
  /** Backspace or Delete alone: the command keeps no key. */
  | { kind: "clear" }
  | { kind: "reserved"; key: string }
  /** Already the command's own key: nothing to change. */
  | { kind: "same"; key: string }
  | { kind: "taken"; key: string; holders: KeyCommandDef[] }
  | { kind: "free"; key: string };

/** `press` is the canonical binding of the key pressed (null for a lone modifier: keep recording). */
export function recordKey(
  defs: readonly KeyCommandDef[],
  overrides: Overrides,
  self: KeyCommandDef,
  press: string | null,
  reserved: readonly string[],
  mac: boolean,
): Recorded | null {
  if (press === null) return null;
  if (press === "Esc") return { kind: "cancel" };
  if (press === "Backspace" || press === "Delete") return { kind: "clear" };
  if (isReserved(press, reserved, mac)) return { kind: "reserved", key: press };
  const own = keysOf(self, overrides);
  if (own.length === 1 && own.some((k) => sameKeys(k, press, mac))) return { kind: "same", key: press };
  const holders = holdersOf(defs, overrides, self, press, mac);
  return holders.length > 0 ? { kind: "taken", key: press, holders } : { kind: "free", key: press };
}

/**
 * Settling a conflict on `key` in favour of `keeper`: every other command of its scope that has
 * the key loses it, in one `keys.set`. The keeper's own keys do not change.
 */
export function keepChange(
  defs: readonly KeyCommandDef[],
  overrides: Overrides,
  keeper: KeyCommandDef,
  key: string,
  mac: boolean,
): KeyBinding[] {
  return holdersOf(defs, overrides, keeper, key, mac).map((other) => ({
    owner: other.owner,
    command: other.id,
    keys: keysOf(other, overrides).filter((k) => !sameKeys(k, key, mac)),
  }));
}

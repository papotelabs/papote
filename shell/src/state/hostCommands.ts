// The commands power plugins add from their page code (`papote.commands.add`, wiki: Plugin sandbox ›
// Hooks): each a Ctrl K palette entry and, with keys, a shortcut, signed with the plugin's name like a
// manifest command. KeymapHost lists them with the others. A key Papote keeps (Ctrl K, Ctrl ,, Esc)
// is refused, as the core refuses it in a manifest; they all go when the plugin's interface changes end.

import { createSignal } from "solid-js";
import { canonical, isReserved } from "../keys/chord";
import type { KeyCommandDef } from "../keys/keymap";
import { onMac } from "../plugins/keys";
import { keys, type RunnableCommand } from "./keymap";

const [list, setList] = createSignal<readonly RunnableCommand[]>([]);

/** The commands power plugins added, in the order added. */
export const hostCommands = list;

/** What a plugin's page code adds: checked by the host API already, but its keys. */
export interface HostCommand {
  id: string;
  title: string;
  keys: readonly string[];
  run: () => void;
}

/**
 * Adds `command` for `plugin`, replacing one of the same id. Throws a `TypeError` for a key that
 * is no key, or one of the keys Papote keeps.
 */
export function addHostCommand(plugin: string, pluginName: string, command: HostCommand): void {
  const defaults: string[] = [];
  for (const key of command.keys) {
    const c = canonical(key);
    if (c === null) throw new TypeError(`commands.add: ${key} is not a key.`);
    if (isReserved(c, keys.reserved, onMac())) throw new TypeError(`commands.add: ${key} is kept by Papote.`);
    if (!defaults.includes(c)) defaults.push(c);
  }
  const def: KeyCommandDef = { owner: plugin, ownerName: pluginName, id: command.id, title: command.title, scope: "global", defaults, locked: false, palette: true };
  const run = command.run;
  setList((l) => [...l.filter((c) => !(c.def.owner === plugin && c.def.id === command.id)), { def, run: () => { run(); } }]);
}

/** Removes the command `id` that `plugin` added. */
export function removeHostCommand(plugin: string, id: string): void {
  setList((l) => l.filter((c) => !(c.def.owner === plugin && c.def.id === id)));
}

/** Removes every command `plugin` added: its interface changes ended. */
export function removeHostCommands(plugin: string): void {
  setList((l) => (l.some((c) => c.def.owner === plugin) ? l.filter((c) => c.def.owner !== plugin) : l));
}

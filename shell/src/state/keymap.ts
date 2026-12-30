// The person's key bindings (`keys.list`, `keys.set`, `keys.reset`; wiki: Plugin manifest, As
// built) and the commands the keymap runs where the shell stands: the shell's own and the
// workspace's plugins'. There is no topic: the bindings are loaded on each `hello` and taken
// from the answer of every change, the latest asked winning (latest.ts). The window's key listener is ui/keys/KeymapHost.tsx.

import type { KeyBinding } from "@bindings/KeyBinding";
import type { KeysListResult } from "@bindings/KeysListResult";
import type { KeysResetParams } from "@bindings/KeysResetParams";
import type { PluginView } from "@bindings/PluginView";
import { createMemo, createRoot, createSignal, untrack } from "solid-js";
import { createStore, reconcile } from "solid-js/store";
import { DEFAULT_RESERVED } from "../keys/chord";
import { canonicalList, overridesOf, type KeyCommandDef } from "../keys/keymap";
import type { PluginCommand, SearchProvider } from "../plugins/contributions";
import { connection, messageOf } from "./client";
import { latestAnswer } from "./latest";
import { runCommand, type CommandSource } from "./shellMenu";

export interface KeysState {
  status: "loading" | "ready" | "error";
  error: string | null;
  bindings: KeyBinding[];
  reserved: string[];
}

export const [keys, setKeys] = createStore<KeysState>({ status: "loading", error: null, bindings: [], reserved: [...DEFAULT_RESERVED] });

/** The overrides by command key, recomputed when the bindings change. */
export const overrides = createRoot(() => createMemo(() => overridesOf(keys.bindings)));

function take(result: KeysListResult): void {
  setKeys({ status: "ready", error: null });
  setKeys("bindings", reconcile(result.bindings, { key: null }));
  setKeys("reserved", reconcile(result.reserved.length > 0 ? result.reserved : [...DEFAULT_RESERVED]));
}

/** The list, a set's answer or a reset's: an answer older than another request is dropped. */
const keysAnswer = latestAnswer();

/** Loads the bindings again: on each `hello`, and when the shortcuts page opens (another window may have changed them). */
export function loadKeys(): void {
  if (untrack(() => keys.status) === "error") setKeys({ status: "loading", error: null });
  void keysAnswer.run(() => connection.request("keys.list", {}), take, (error) => {
    setKeys({ status: "error", error: messageOf(error) });
  });
}
connection.onReady(() => { loadKeys(); });

/** A change's answer, the new list, taken unless a later request was made meanwhile; its refusal is thrown. */
async function change(ask: () => Promise<KeysListResult>): Promise<void> {
  const mine = keysAnswer.take();
  const result = await ask();
  if (keysAnswer.holds(mine)) take(result);
}

/** At most this many commands per call, as the core takes. */
export const MAX_PER_CALL = 200;

/**
 * Sets overrides, all or none (a **Replace** names both commands); the answer is the new list.
 * More than MAX_PER_CALL at once is refused whole, as the core would.
 */
export async function setBindings(bindings: KeyBinding[]): Promise<void> {
  if (bindings.length > MAX_PER_CALL) throw new RangeError(`At most ${String(MAX_PER_CALL)} shortcuts can be set at once.`);
  await change(() => connection.request("keys.set", { bindings }));
}

/** Back to the defaults, for some commands or whole owners; split in calls of at most 200. */
export async function resetBindings(params: KeysResetParams): Promise<void> {
  const commands = params.commands ?? [];
  const owners = params.owners ?? [];
  if (commands.length + owners.length <= MAX_PER_CALL) {
    await change(() => connection.request("keys.reset", params));
    return;
  }
  for (let i = 0; i < owners.length; i += MAX_PER_CALL) await change(() => connection.request("keys.reset", { owners: owners.slice(i, i + MAX_PER_CALL) }));
  for (let i = 0; i < commands.length; i += MAX_PER_CALL) await change(() => connection.request("keys.reset", { commands: commands.slice(i, i + MAX_PER_CALL) }));
}

/**
 * A command the keymap and the palette can run, with what it is called with and how it was run;
 * `capture`: the handle of the screen the desktop app took on a system-wide key press.
 */
export interface RunnableCommand {
  def: KeyCommandDef;
  run: (context: Record<string, unknown>, source: CommandSource, capture?: string) => void | Promise<void>;
  /** A plugin's command: the plugin, whose grant says whether its key may be system-wide. */
  plugin?: PluginView;
}

/** A plugin's `shell.command` as the keymap knows it. */
export function pluginCommandDef(c: PluginCommand): KeyCommandDef {
  const def: KeyCommandDef = {
    owner: c.plugin.id,
    ownerName: c.plugin.name,
    id: c.command.id,
    title: c.command.title,
    scope: c.command.scope ?? "global",
    defaults: canonicalList(c.command.keys),
    locked: false,
    palette: true,
  };
  if (c.command.icon !== undefined) def.icon = c.command.icon;
  if (c.command.group !== undefined) def.group = c.command.group;
  if (c.command.global) def.global = true;
  return def;
}

/** A plugin's command, run with `plugin.runCommand` (its bare id and `context`) or by following its `link`. */
export function pluginRunnable(workspace: string, c: PluginCommand): RunnableCommand {
  return {
    def: pluginCommandDef(c),
    run: (context, source, capture) => runCommand(workspace, c.plugin, c.command, context, source, capture),
    plugin: c.plugin,
  };
}

/** Where the keymap stands, written by ui/keys/KeymapHost.tsx: the workspace and what it lends. */
export interface KeyPlace {
  workspace: string | null;
  commands: RunnableCommand[];
  providers: SearchProvider[];
  /** The plugins added to the workspace, whose settings pages the header search finds. */
  plugins?: { id: string; name: string }[];
}

const [place, setPlace] = createSignal<KeyPlace>({ workspace: null, commands: [], providers: [] });
export const keyPlace = place;
export const setKeyPlace = setPlace;

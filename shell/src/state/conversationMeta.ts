// What a conversation's pills (the `meta` items plugins attach: ui/dock/MetaPills.tsx) say and
// do, apart from how they are drawn: the tone of a state, the tooltip, which pills fit a row, and
// running an item's action, a command of the plugin that owns the item.

import type { MetaItem } from "@bindings/MetaItem";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import { commandList, type PluginCommand } from "../plugins/contributions";
import { cmt } from "./conversationMetaStrings";
import { workFacts } from "./plugins";
import { factsOf, runCommand } from "./shellMenu";

/** How many pills a row draws before "+N". */
export const META_SHOWN = 3;

/** The colour family of a pill: from the item's `state`, neutral for one the shell does not know. */
export type MetaTone = "ok" | "accent" | "bad" | "neutral";

const TONES: Readonly<Record<string, MetaTone>> = {
  open: "ok",
  merged: "accent",
  closed: "bad",
  failed: "bad",
  draft: "neutral",
};

/** The tone of `state` (none, or one the table does not hold itself, such as `constructor`: neutral). */
export function metaTone(state: string | undefined): MetaTone {
  return state !== undefined && Object.hasOwn(TONES, state) ? (TONES[state] ?? "neutral") : "neutral";
}

/** The tooltip: the item's title, else its label with its state. */
export function metaTooltip(item: MetaItem): string {
  if (item.title !== undefined && item.title !== "") return item.title;
  return item.state === undefined ? item.label : cmt("pill.tip", { label: item.label, state: item.state });
}

/** The pill's accessible name: its label, what it is, and its state. */
export function metaName(item: MetaItem): string {
  const values = { label: item.label, kind: item.kind, state: item.state ?? "" };
  return item.state === undefined ? cmt("pill.name", values) : cmt("pill.nameState", values);
}

/** The items a row draws, and those it leaves for "+N". */
export function metaSplit(items: readonly MetaItem[], shown: number = META_SHOWN): { shown: MetaItem[]; rest: MetaItem[] } {
  return { shown: items.slice(0, shown), rest: items.slice(shown) };
}

/** The command `command` of `item`'s plugin, when it offers it now (its `when` holding). */
export function metaCommand(snapshot: PluginsSnapshot | undefined, workspace: string, item: MetaItem, command: string): PluginCommand | null {
  const key = `${item.plugin}.${command}`;
  return commandList(snapshot, workFacts(snapshot, workspace)).find((c) => c.key === key) ?? null;
}

/**
 * Runs `action` of `item`: the plugin's command, with a copy of the item taken now as its
 * argument (`{ item }`), a command backed by an `event` getting it in its notice too. Its failure
 * is said in a toast signed by the plugin (shellMenu.ts). Answers whether the plugin offered the command.
 */
export function runMetaAction(workspace: string, command: PluginCommand | null, item: MetaItem): boolean {
  if (command === null) return false;
  const facts = factsOf({ item });
  void runCommand(workspace, command.plugin, command.command, facts, "palette", undefined, facts);
  return true;
}

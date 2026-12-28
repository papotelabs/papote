// The items plugins lend a conversation's own menus (`shell.menu`, place `conversation/item`;
// wiki: Plugin manifest, "shell.menu"): the one list behind the list row's right-click, the open
// conversation's ⋯ and its header's right-click (ui/dock/PluginItems.tsx, dockMenus.ts). The
// shell knows none of them: it draws what the plugins of the CONVERSATION's workspace lend,
// whatever workspace the page frames (Home lists every workspace's conversations), and none for
// a conversation outside any workspace. Several selected rows get none either: an item acts on
// one conversation (ui/dock/BulkItems.tsx).
//
// Picking one goes through `runMenuItem` (state/shellMenu.ts): its handler's route is followed,
// its failure said in a toast signed by the plugin. The conversation is not opened by it.

import type { Conversation } from "@bindings/Conversation";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import { createMemo, type Accessor } from "solid-js";
import { CONVERSATION_ITEM_PLACE } from "../plugins/contributions";
import { keyLabel, onMac } from "../plugins/keys";
import { menuBlocks, usePlugins, workFacts, type MenuItem } from "./plugins";
import { workPlace } from "./sharedFolder";
import { runMenuItem } from "./shellMenu";

/** What of a conversation its items are told and matched against. */
export type Lender = Pick<Conversation, "id" | "title" | "workspace" | "workingFolder" | "ownWorkingFolder">;

/** One item a plugin lends, as both kinds of menu draw it. */
export interface PluginItem {
  /** `plugin.<plugin id>.<entry id>`: its `data-action` in a drawn menu, its id in a menu as data. */
  id: string;
  /** The plugin's own words, shown as given. */
  label: string;
  icon?: string;
  /** Shown only, written for the OS. */
  keys?: string;
  danger: boolean;
  run: () => void;
}

/**
 * The facts an item's handler gets and its `when.context` is matched against: the conversation's
 * id and title, where it works (`workPlace` of state/sharedFolder.ts) and, for a folder that
 * exists (its own or one it shares), that folder's path. No folder otherwise: its own is not made
 * yet, or it works in the workspace folder.
 */
export function conversationFacts(conversation: Lender): Record<string, unknown> {
  const place = workPlace(conversation);
  const facts: Record<string, unknown> = { conversation: conversation.id, title: conversation.title, workPlace: place.kind };
  if (place.kind === "own" || place.kind === "shared") facts.folder = place.folder.path;
  return facts;
}

function itemOf(item: MenuItem, run: () => void, mac: boolean): PluginItem {
  const key = item.keys[0];
  return {
    id: `plugin.${item.plugin.id}.${item.entry.id}`,
    label: item.title,
    ...(item.icon === null ? {} : { icon: item.icon }),
    ...(key === undefined ? {} : { keys: keyLabel(key, mac) }),
    danger: item.entry.danger,
    run,
  };
}

/**
 * The items the plugins of `snapshot` (the conversation's workspace's) lend `conversation`, one
 * list per group, to be split by lines: each plugin's groups in plugin order, as `menuBlocks`
 * sorts them. None outside a workspace, from a failed plugin, or whose `when` does not hold.
 * `file`: the open file, when the page shows that workspace. The facts are taken now: an item
 * runs with those it was drawn with.
 */
export function pluginItemsOf(conversation: Lender, snapshot: PluginsSnapshot | undefined, file: string | null = null): PluginItem[][] {
  const workspace = conversation.workspace;
  if (workspace === null) return [];
  const context = conversationFacts(conversation);
  const request = { workspace, place: CONVERSATION_ITEM_PLACE, context };
  const mac = onMac();
  const groups: PluginItem[][] = [];
  for (const block of menuBlocks(snapshot, CONVERSATION_ITEM_PLACE, context, file, null)) {
    for (const group of block.groups) {
      // A submenu has no place in these menus; the core refuses one, so this is a second guard.
      const items = group.filter((item) => item.entry.submenu === undefined).map((item) => itemOf(item, () => { void runMenuItem(request, item); }, mac));
      if (items.length > 0) groups.push(items);
    }
  }
  return groups;
}

/**
 * The plugin items of `conversation()`, from its own workspace's plugins (subscribed while the
 * caller lives; none read for a conversation outside any workspace). Empty while they load.
 */
export function usePluginItems(conversation: Accessor<Lender>): Accessor<PluginItem[][]> {
  const plugins = usePlugins(() => conversation().workspace);
  return createMemo(() => {
    const c = conversation();
    const data = plugins().data;
    return pluginItemsOf(c, data, c.workspace === null ? null : workFacts(data, c.workspace).file);
  });
}

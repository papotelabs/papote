// What a message's right-click adds after its three copy items (wiki: Plugin system › Core slots,
// place `conversation/message`; Prepared conversations): the items plugins lend that place and its
// prepared conversations, grouped as the shell's `shell.menu` groups them (menuSections: a block per
// plugin, its presets after its items, the person's own last), each block after a line. Drawn by
// the library's context menu with the copy items, so the selection's Copy, the Menu key, Shift+F10
// and a long press stay as they were. From the plugins and presets of the CONVERSATION's workspace;
// none outside any workspace. A handler's submenu is left out: this menu's entries are known when it
// opens, and a handler's list is asked of the plugin.
//
// The facts are `conversation` (its id), `message` (the message's text as written, its text blocks
// joined; left out when it has none, so a preset naming it is greyed) and `role`, taken when the
// menu opens: a message still streaming gives its text so far.

import type { Message } from "@bindings/Message";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import type { PreparedPreset } from "@bindings/PreparedPreset";
import { untrack, type Accessor } from "solid-js";
import { keyLabel, onMac } from "../../plugins/keys";
import type { MenuItem } from "../../plugins/contributions";
import { menuBlocks, usePlugins, workFacts } from "../../state/plugins";
import { menuSections, needsOf, presetsAt, type PresetItem } from "../../state/preparedMenu";
import { usePresets } from "../../state/preparedPresets";
import { MESSAGE_PLACE } from "../../state/preparedSettingsPlaces";
import { runPreset, selectionInTab, type PickPlace } from "../../state/preparedStart";
import { runMenuItem, type MenuRun } from "../../state/shellMenu";
import { SEPARATOR, type MenuEntry } from "../lib/contextMenu";

/** The facts of `message` its items are told and matched against. */
export function messageFacts(message: Pick<Message, "conversationId" | "role" | "blocks">): Record<string, string> {
  const text = message.blocks.flatMap((b) => (b.type === "text" ? [b.text] : [])).join("\n\n");
  return { conversation: message.conversationId, ...(text.trim() === "" ? {} : { message: text }), role: message.role };
}

/** Where the menu opened: the conversation's workspace, what it holds, and what the window gave then. */
export interface LendsAt {
  workspace: string;
  snapshot: PluginsSnapshot | undefined;
  presets: readonly PreparedPreset[] | undefined;
  /** The open file, for `when` and `papote.file`, when the page shows that workspace. */
  file: string | null;
  /** `papote.selection`: the open tab's, read as the menu opens. */
  selection?: string;
}

/** What picking an entry does: the real ones by default; the tests hand in their own. */
export interface LendActs {
  item: (r: MenuRun, item: MenuItem) => void;
  preset: (place: PickPlace, item: PresetItem) => void;
}

const ACTS: LendActs = {
  item: (r, item) => { void runMenuItem(r, item); },
  preset: (place, item) => { void runPreset(place, item); },
};

/** The entries the plugins and presets of `at` add to `message`'s menu, each block after a line. */
export function messageLends(message: Pick<Message, "conversationId" | "role" | "blocks">, at: LendsAt, acts: LendActs = ACTS): MenuEntry[] {
  const context = messageFacts(message);
  const run: MenuRun = { workspace: at.workspace, place: MESSAGE_PLACE, context };
  const pick: PickPlace = {
    workspace: at.workspace,
    place: MESSAGE_PLACE,
    context,
    ...(at.selection === undefined ? {} : { selection: at.selection }),
    ...(at.file === null ? {} : { file: at.file }),
  };
  const blocks = menuBlocks(at.snapshot, MESSAGE_PLACE, context, at.file, null);
  const presets = presetsAt(at.presets, at.snapshot, { workspace: at.workspace, place: MESSAGE_PLACE, context, file: at.file });
  const mac = onMac();
  const entries: MenuEntry[] = [];
  for (const section of menuSections(blocks, presets, null)) {
    entries.push(SEPARATOR);
    for (const group of section.groups) {
      entries.push(SEPARATOR);
      for (const item of group) {
        if (item.entry.submenu !== undefined) continue;
        const key = item.keys[0];
        entries.push({
          id: `${item.plugin.id}.${item.entry.id}`,
          label: item.title,
          ...(item.icon === null ? {} : { icon: item.icon }),
          ...(key === undefined ? {} : { keys: keyLabel(key, mac) }),
          danger: item.entry.danger,
          run: () => { acts.item(run, item); },
        });
      }
    }
    if (section.presets.length > 0) entries.push(SEPARATOR);
    for (const item of section.presets) {
      const needs = needsOf(item);
      entries.push({
        id: item.id,
        label: item.preset.title,
        icon: item.icon,
        ...(needs === undefined ? {} : { detail: needs }),
        disabled: item.missing.length > 0,
        run: () => { acts.preset(pick, item); },
      });
    }
  }
  return entries;
}

/**
 * The lends of the messages of a conversation in `workspace()` (null: none), its plugins and
 * presets subscribed while the caller lives; read when a menu opens, never tracked.
 */
export function useMessageLends(workspace: Accessor<string | null>): (message: Message) => MenuEntry[] {
  const plugins = usePlugins(workspace);
  const presets = usePresets(workspace);
  return (message) => untrack(() => {
    const ws = workspace();
    if (ws === null) return [];
    const data = plugins().data;
    const selection = selectionInTab();
    return messageLends(message, {
      workspace: ws,
      snapshot: data,
      presets: presets(),
      file: workFacts(data, ws).file,
      ...(selection === undefined ? {} : { selection }),
    });
  });
}

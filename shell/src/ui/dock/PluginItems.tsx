// The items plugins lend a conversation's menus (state/conversationPluginItems.ts), drawn in the
// ⋯ menu and the row menu (ConversationMenu.tsx's SharedItems): a block of its own after the
// items that lead somewhere (Open, Open in full view, the worktree, Move), each group under a
// line. Nothing is drawn, no line either, when no plugin lends anything. The header's right-click
// holds the same items as data (dockMenus.ts).

import { For } from "solid-js";
import type { PluginItem } from "../../state/conversationPluginItems";
import { MenuDivider, MenuItem } from "../lib";

export function PluginItems(props: { groups: readonly (readonly PluginItem[])[] }) {
  return (
    <For each={props.groups}>
      {(group) => (
        <>
          <MenuDivider />
          <For each={group}>
            {(item) => (
              <MenuItem
                icon={item.icon}
                label={item.label}
                keys={item.keys}
                danger={item.danger}
                data-action={item.id}
                data-plugin-item=""
                onSelect={() => { item.run(); }}
              />
            )}
          </For>
        </>
      )}
    </For>
  );
}

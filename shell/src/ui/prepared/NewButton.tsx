// The conversation list's split ＋ New button (wiki: Prepared conversations › Screens › 1A; Secret
// conversations): the ＋ part opens the New-conversation form, as before; the ▾ part opens the New
// menu: New conversation, then New secret conversation (a lock, the warning tone: it creates one
// kept in memory only, state/secretStart.ts), then, in a workspace, the presets whose places include
// the New menu (ShellMenu.tsx's wand list at `new-menu`: icon, title, setup, how it starts, then
// Configure prepared conversations…). Outside a workspace (Home's list), or when Settings switched
// the place's presets off, the menu holds the two items alone.

import { For, createSignal } from "solid-js";
import { NEW_MENU } from "../../state/preparedMenu";
import { wandHiddenAt } from "../../state/preparedPresets";
import { scv } from "../../state/secretConvStrings";
import { startSecretConversation } from "../../state/secretStart";
import { openShellMenu, type ShellMenuItem } from "../../state/shellMenu";
import { Button, Menu, MenuItem } from "../lib";
import { belowOf } from "../plugins/remoteCtx";

export function NewButton(props: {
  /** The list's workspace; null on Home: no presets. */
  workspace: string | null;
  onNew: () => void;
}) {
  const [homeMenu, setHomeMenu] = createSignal<HTMLButtonElement | null>(null);
  /** The New menu's own items: the plain one and the secret one, under it. */
  const items = (): ShellMenuItem[] => [
    { id: "new-conversation", label: scv("menu.plain"), icon: "plus", run: () => { props.onNew(); } },
    { id: "new-secret", label: scv("menu.secret"), icon: "lock", detail: scv("menu.secretDetail"), tone: "warning", run: () => { void startSecretConversation(props.workspace); } },
  ];
  const openMenu = (e: MouseEvent & { currentTarget: HTMLButtonElement }) => {
    const workspace = props.workspace;
    if (workspace === null) {
      setHomeMenu(e.currentTarget);
      return;
    }
    openShellMenu({
      workspace,
      place: NEW_MENU,
      context: {},
      owner: null,
      at: belowOf(e.currentTarget),
      returnFocus: e.currentTarget,
      only: "prepared",
      newItems: items(),
      ...(wandHiddenAt(workspace, NEW_MENU) ? { noPrepared: true } : {}),
    });
  };
  return (
    <>
      <span class="inline-flex flex-none items-stretch" role="group" aria-label="New conversation" data-part="new-split">
        <Button tone="primary" class="rounded-e-none" data-action="new-conversation" onPress={() => { props.onNew(); }}>＋ New</Button>
        {/* A Button, not an IconButton: only a Button has the primary fill, so the two halves read as one. */}
        <Button
          icon="chevron-down"
          label={scv("menu.label")}
          title={scv("menu.label")}
          tone="primary"
          aria-haspopup="menu"
          class="rounded-s-none border-s-on-accent/30"
          data-action="new-from-prepared"
          onPress={openMenu}
        />
      </span>
      <Menu open={homeMenu() !== null} anchor={homeMenu() ?? undefined} label={scv("menu.label")} id="new-home-menu" onClose={() => { setHomeMenu(null); }}>
        <For each={items()}>
          {(item) => (
            <MenuItem
              label={item.label}
              icon={item.icon}
              detail={item.detail}
              class={item.tone === "warning" ? "text-pending-text" : undefined}
              data-menu-item={`shell.${item.id}`}
              onSelect={() => { item.run(); }}
            />
          )}
        </For>
      </Menu>
    </>
  );
}

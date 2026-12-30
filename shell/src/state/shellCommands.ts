// The core's own commands (owner `papote`), registered in the keymap like a plugin's: the three
// reserved keys (wiki: Plugin manifest, "Keys and focus scopes": `Mod+K`, `Mod+,`, `Esc`), drawn
// locked, and the shell's actions the mockup lists (keyboard-shortcuts.html). Their defaults are
// the shell's; the person rebinds them on Settings › Keyboard shortcuts like any other.

import type { KeyCommandDef } from "../keys/keymap";
import { PAPOTE } from "../keys/keymap";
import type { RunnableCommand } from "./keymap";
import { collapsed, setCollapsed, setTabsCollapsed, showConversations, startNewConversation, tabsCollapsed } from "./layout";
import { signOutAndReload, signOutEverywhereAndReload, signedInBrowser } from "./browserAuth";
import { openPalette } from "./palette";
import { sit } from "./signInStrings";
import { goBack, goForward, homeHref, marketplaceHref, navigate, settingsHref } from "./router";
import { DEFAULT_PAGE } from "./settingsCategories";
import { TAB_STRIP_SCOPE, moveFocusedTab } from "./tabStripKeys";

/** English for now, in one place (wiki: UI component guidelines, "Until the layer exists"). */
const TITLES = {
  palette: "Search or run a command",
  settings: "Open Settings",
  dismiss: "Close the menu, dialog or bar",
  home: "Go to Home",
  newConversation: "New conversation",
  conversations: "Show or hide the conversations",
  shortcuts: "Keyboard shortcuts",
  marketplace: "Open the Marketplace",
  workspacePlugins: "Show this workspace's plugins",
  back: "Back",
  forward: "Forward",
  tabLeft: "Move the tab left",
  tabRight: "Move the tab right",
  tabUp: "Move the tab up",
  tabDown: "Move the tab down",
  tabsRail: "Collapse or expand the tabs sidebar",
} as const;

export const PAPOTE_NAME = "Papote";

function def(id: string, title: string, defaults: string[], extra: Partial<KeyCommandDef> = {}): KeyCommandDef {
  return { owner: PAPOTE, ownerName: PAPOTE_NAME, id, title, scope: "global", defaults, locked: false, palette: true, ...extra };
}

/** The reserved ones are the shell's: the listener handles them before any scope. */
export const PALETTE_COMMAND = def("palette", TITLES.palette, ["Mod+K"], { locked: true, palette: false, icon: "search" });
export const SETTINGS_COMMAND = def("settings", TITLES.settings, ["Mod+,"], { locked: true, icon: "settings" });
const DISMISS_COMMAND = def("dismiss", TITLES.dismiss, ["Esc"], { locked: true, palette: false });

/** The top bar's Back and Forward: Alt+← and Alt+→ do nothing in a text field (word moves on macOS). */
export const BACK_COMMAND = def("history.back", TITLES.back, ["Alt+ArrowLeft"], { icon: "chevron-left", outsideText: true });
export const FORWARD_COMMAND = def("history.forward", TITLES.forward, ["Alt+ArrowRight"], { icon: "chevron-right", outsideText: true });

/**
 * The workspace tabs' moves, with a tab of the tabs rail (or of the compact top bar's strip)
 * focused: Alt+Shift+↑/↓ by default, and Alt+Shift+←/→ as before the rail, ← and ↑ toward the start.
 */
const tabMove = { scope: TAB_STRIP_SCOPE, palette: false };
export const TAB_LEFT_COMMAND = def("tab.moveLeft", TITLES.tabLeft, ["Alt+Shift+ArrowLeft"], { ...tabMove, icon: "arrow-left" });
export const TAB_RIGHT_COMMAND = def("tab.moveRight", TITLES.tabRight, ["Alt+Shift+ArrowRight"], { ...tabMove, icon: "arrow-right" });
export const TAB_UP_COMMAND = def("tab.moveUp", TITLES.tabUp, ["Alt+Shift+ArrowUp"], { ...tabMove, icon: "arrow-up" });
export const TAB_DOWN_COMMAND = def("tab.moveDown", TITLES.tabDown, ["Alt+Shift+ArrowDown"], { ...tabMove, icon: "arrow-down" });
/** The tabs rail's collapse button's, in the palette; no default key. */
export const TABS_RAIL_COMMAND = def("tabs.toggleSidebar", TITLES.tabsRail, [], { icon: "panel-left" });

/** The shell's commands, for the workspace the window shows (null: none, as on Home). */
export function shellCommands(workspace: string | null): RunnableCommand[] {
  const go = (href: string) => () => { navigate(href); };
  return [
    { def: PALETTE_COMMAND, run: openPalette },
    { def: SETTINGS_COMMAND, run: go(settingsHref(DEFAULT_PAGE, workspace)) },
    // Each menu, dialog and bar closes itself on Esc; listed so the person sees the key is taken.
    { def: DISMISS_COMMAND, run: () => undefined },
    { def: BACK_COMMAND, run: goBack },
    { def: FORWARD_COMMAND, run: goForward },
    { def: TAB_LEFT_COMMAND, run: () => { moveFocusedTab(-1); } },
    { def: TAB_RIGHT_COMMAND, run: () => { moveFocusedTab(1); } },
    { def: TAB_UP_COMMAND, run: () => { moveFocusedTab(-1); } },
    { def: TAB_DOWN_COMMAND, run: () => { moveFocusedTab(1); } },
    { def: TABS_RAIL_COMMAND, run: () => { setTabsCollapsed(!tabsCollapsed()); } },
    { def: def("home", TITLES.home, [], { icon: "house" }), run: go(homeHref()) },
    {
      def: def("conversation.new", TITLES.newConversation, ["Mod+Shift+N"], { icon: "plus" }),
      run: startNewConversation,
    },
    {
      def: def("conversations.toggle", TITLES.conversations, ["Mod+J"], { icon: "panel-right" }),
      run: () => {
        if (collapsed()) showConversations();
        else setCollapsed(true);
      },
    },
    { def: def("shortcuts", TITLES.shortcuts, [], { icon: "keyboard" }), run: go(settingsHref("papote/keyboard-shortcuts", workspace)) },
    { def: def("marketplace", TITLES.marketplace, [], { icon: "package" }), run: go(marketplaceHref(workspace)) },
    // A browser tab holding a session: Sign out here too, for Settings is out of reach before a workspace exists.
    ...(signedInBrowser()
      ? [
          { def: def("signOut", sit("signOut"), []), run: () => { void signOutAndReload(); } },
          { def: def("signOutEverywhere", sit("signOutEverywhere"), []), run: () => { void signOutEverywhereAndReload(); } },
        ]
      : []),
    // The workspace's Plugins page: the Marketplace narrowed to what it has added (`?show=added`).
    ...(workspace === null
      ? []
      : [{ def: def("workspace.plugins", TITLES.workspacePlugins, [], { icon: "package" }), run: go(marketplaceHref(workspace, null, true)) }]),
  ];
}

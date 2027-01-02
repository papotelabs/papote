// What the tabs rail (TabsRail.tsx) and the compact top bar's strip (HeaderTabs.tsx) share: the
// workspace's tabs whose `when` holds, in the person's order (state/tabOrder.ts), less those they
// hid; the open one; the moves by one place (the keymap's Move up / down, left / right, lent while
// drawn, state/tabStripKeys.ts) and by a drag; Hide; and a tab's menu (right-click, the Menu key,
// Shift+F10): its moves, Hide tab, then the `shell.menu` items plugins lend its title
// (`tab:<id>/title`). The addresses keep pluginTabs' order: `/w/<ws>` is still its first tab.

import { createMemo, onCleanup } from "solid-js";
import { keysOf, type KeyCommandDef } from "../../keys/keymap";
import { keyLabel, onMac } from "../../plugins/keys";
import { overrides } from "../../state/keymap";
import { pluginTabs, tabAt, usePlugins, useWorkFacts, type PluginTab } from "../../state/plugins";
import { route } from "../../state/router";
import { TAB_DOWN_COMMAND, TAB_LEFT_COMMAND, TAB_RIGHT_COMMAND, TAB_UP_COMMAND } from "../../state/shellCommands";
import { openShellMenu } from "../../state/shellMenu";
import { lendTabMove } from "../../state/tabStripKeys";
import { arrangeTabs, movedBefore, movedTo, resetOrder, saveTabPrefs, steppedTo, tabPrefs, withHidden, type TabPrefs } from "../../state/tabOrder";
import { tabt } from "../../state/tabStrings";
import { dropTarget, type ReorderTarget } from "../lib/listOrder";
import { createRowDrag } from "../lib/rowDrag";

export const segments = (tabs: readonly PluginTab[]) => tabs.map((t) => t.segment);

/** A command's first key now, as the menu shows it; none once the person unbound it. */
export function keysLabel(def: KeyCommandDef, mac: boolean): string | undefined {
  const key = keysOf(def, overrides())[0];
  return key === undefined ? undefined : keyLabel(key, mac);
}

/** The moves a list's menu offers: up and down for the rail, left and right for the strip. */
const MOVES = {
  y: { back: { id: "tab-move-up", label: "menu.up", icon: "arrow-up", def: TAB_UP_COMMAND }, forth: { id: "tab-move-down", label: "menu.down", icon: "arrow-down", def: TAB_DOWN_COMMAND } },
  x: { back: { id: "tab-move-left", label: "menu.left", icon: "arrow-left", def: TAB_LEFT_COMMAND }, forth: { id: "tab-move-right", label: "menu.right", icon: "arrow-right", def: TAB_RIGHT_COMMAND } },
} as const;

export interface TabsModelOptions {
  slug: () => string;
  /** The list's direction: its menu's moves and its drag. */
  axis: "x" | "y";
  /** The element holding the tabs (each `[data-key]`), for the focus to stay on a moved tab. */
  list: () => HTMLElement | undefined;
  /** The "All tabs" button, which takes the focus once a tab is hidden. */
  allButton: () => HTMLElement | undefined;
}

export function createTabsModel(opts: TabsModelOptions) {
  const plugins = usePlugins(opts.slug);
  const facts = useWorkFacts(() => plugins().data);
  const tabs = createMemo(() => pluginTabs(plugins().data, facts()));
  const prefs = () => tabPrefs(opts.slug());
  const all = createMemo(() => arrangeTabs(tabs(), prefs()));
  const hidden = createMemo(() => new Set(prefs().hidden));
  const shown = createMemo(() => all().filter((t) => !hidden().has(t.segment)));
  // The open tab: none on another page of the workspace's (Settings), never the first one by default.
  const current = createMemo(() => {
    const r = route();
    return r.name === "workspace" && r.slug === opts.slug() ? tabAt(tabs(), r.tab)?.segment ?? null : null;
  });
  /** The open tab when it is hidden: the "All tabs" button stands for it. */
  const hiddenCurrent = createMemo(() => {
    const c = current();
    return c !== null && hidden().has(c) ? all().find((t) => t.segment === c) ?? null : null;
  });
  /** The order is pluginTabs' own: Reset order has nothing to do. */
  const defaultOrder = createMemo(() => all().every((t, i) => t.segment === tabs()[i]?.segment));

  const save = (next: TabPrefs | null) => {
    if (next) saveTabPrefs(opts.slug(), next);
    return next !== null;
  };
  /** The tab keeps the focus once it moved (Solid moves its element). */
  const refocus = (segment: string) => {
    queueMicrotask(() => { opts.list()?.querySelector<HTMLElement>(`[data-key="${CSS.escape(segment)}"]`)?.focus(); });
  };
  const step = (segment: string, by: -1 | 1) => {
    if (save(steppedTo(prefs(), segments(all()), segment, by, segments(shown())))) refocus(segment);
  };
  const hide = (segment: string, on: boolean) => { save(withHidden(prefs(), segment, on)); };
  // The moves are keymap commands of the list's scope.
  // eslint-disable-next-line solid/reactivity -- the move runs from the keymap's keydown, an event handler
  onCleanup(lendTabMove((segment, by) => { step(segment, by); }, () => opts.list()));

  const drag = createRowDrag({
    axis: opts.axis,
    item: "[data-key]",
    // The tabs are links: a press on one may start a drag.
    pressable: () => true,
    enabled: () => true,
    moving: (key) => [key],
    target: (keys, over, side) => dropTarget([segments(shown())], keys, over, side, false),
    drop: (keys, to) => {
      const key = keys[0];
      if (key !== undefined) save(movedBefore(prefs(), segments(all()), key, to.before, segments(shown())));
    },
  });

  const openMenu = (t: PluginTab, at: { x: number; y: number }, from: HTMLElement): boolean => {
    const visible = segments(shown());
    const i = visible.indexOf(t.segment);
    const mac = onMac();
    const moves = MOVES[opts.axis];
    openShellMenu({
      workspace: opts.slug(),
      place: `tab:${t.segment}/title`,
      context: { tab: t.segment },
      owner: t.plugin.id,
      at,
      returnFocus: from,
      shellItems: [
        { id: moves.back.id, label: tabt(moves.back.label), icon: moves.back.icon, keys: keysLabel(moves.back.def, mac), disabled: i <= 0, run: () => { step(t.segment, -1); } },
        { id: moves.forth.id, label: tabt(moves.forth.label), icon: moves.forth.icon, keys: keysLabel(moves.forth.def, mac), disabled: i < 0 || i >= visible.length - 1, run: () => { step(t.segment, 1); } },
        {
          id: "tab-hide",
          label: tabt("menu.hide"),
          icon: "eye-off",
          // The tab leaves the list: the focus goes to the "All tabs" button, which lists it.
          run: () => { hide(t.segment, true); queueMicrotask(() => { opts.allButton()?.focus(); }); },
        },
      ],
    });
    return true;
  };

  return {
    plugins,
    tabs,
    all,
    hidden,
    shown,
    current,
    hiddenCurrent,
    defaultOrder,
    hide,
    drag,
    openMenu,
    move: (segment: string, to: ReorderTarget) => { save(movedTo(prefs(), segments(all()), segment, to)); },
    reset: () => { save(resetOrder(prefs())); },
  };
}

export type TabsModel = ReturnType<typeof createTabsModel>;

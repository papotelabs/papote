// Lucide icons the shell's own screens name: a conversation's Compact (`shrink`) and Learn
// (`graduation-cap`) in its menus (ui/dock/dockMenus.ts), and a pane's (`panel-right`, and
// `panel-left` for a plugin's pane that names none), the conversation list's tag picker (`hash`),
// and the tabs rail's foot (its Marketplace link's `store`, All tabs, the collapse button). Spread into Icon.tsx's table;
// test/shellIconsUsed.test.ts holds every name the shell's code names drawn.

import type { JSX } from "solid-js";

export const SHELL_ICONS: Record<string, () => JSX.Element> = {
  shrink: () => (
    <>
      <path d="m15 15 6 6m-6-6v4.8m0-4.8h4.8" /><path d="M9 19.8V15m0 0H4.2M9 15l-6 6" />
      <path d="M15 4.2V9m0 0h4.8M15 9l6-6" /><path d="M9 4.2V9m0 0H4.2M9 9 3 3" />
    </>
  ),
  "graduation-cap": () => (
    <>
      <path d="M21.42 10.922a1 1 0 0 0-.019-1.838L12.83 5.18a2 2 0 0 0-1.66 0L2.6 9.08a1 1 0 0 0 0 1.832l8.57 3.908a2 2 0 0 0 1.66 0z" />
      <path d="M22 10v6" /><path d="M6 12.5V16a6 3 0 0 0 12 0v-3.5" />
    </>
  ),
  "panel-left": () => (
    <>
      <rect width="18" height="18" x="3" y="3" rx="2" /><path d="M9 3v18" />
    </>
  ),
  "panel-right": () => (
    <>
      <rect width="18" height="18" x="3" y="3" rx="2" /><path d="M15 3v18" />
    </>
  ),
  // The conversation list's tag picker in a narrow head (ui/dock/ListTools.tsx's TagFilter).
  hash: () => (
    <>
      <path d="M4 9h16" /><path d="M4 15h16" /><path d="M10 3 8 21" /><path d="m16 3-2 18" />
    </>
  ),
  // The tabs rail's collapse button (ui/frame/TabsRail.tsx), and its All tabs.
  "panel-left-close": () => (
    <>
      <rect width="18" height="18" x="3" y="3" rx="2" /><path d="M9 3v18" /><path d="m16 15-3-3 3-3" />
    </>
  ),
  "panel-left-open": () => (
    <>
      <rect width="18" height="18" x="3" y="3" rx="2" /><path d="M9 3v18" /><path d="m14 9 3 3-3 3" />
    </>
  ),
  "layout-grid": () => (
    <>
      <rect width="7" height="7" x="3" y="3" rx="1" /><rect width="7" height="7" x="14" y="3" rx="1" />
      <rect width="7" height="7" x="14" y="14" rx="1" /><rect width="7" height="7" x="3" y="14" rx="1" />
    </>
  ),
  // The tabs rail's Marketplace link, above All tabs.
  store: () => (
    <>
      <path d="M15 21v-5a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v5" />
      <path d="M17.774 10.31a1.12 1.12 0 0 0-1.549 0 2.5 2.5 0 0 1-3.451 0 1.12 1.12 0 0 0-1.548 0 2.5 2.5 0 0 1-3.452 0 1.12 1.12 0 0 0-1.549 0 2.5 2.5 0 0 1-3.77-3.248l2.889-4.184A2 2 0 0 1 7 2h10a2 2 0 0 1 1.653.873l2.895 4.192a2.5 2.5 0 0 1-3.774 3.244" />
      <path d="M4 10.95V19a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-8.05" />
    </>
  ),
};

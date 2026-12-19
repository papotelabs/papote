// Lucide icons the Monitor plugin's manifest names (plugins/monitor/plugin.json: the plugin, its
// tab, its status items and its dashboard panels) that the table has no other use for; spread into
// Icon.tsx's table.

import type { JSX } from "solid-js";

export const MONITOR_ICONS: Record<string, () => JSX.Element> = {
  activity: () => <path d="M22 12h-2.48a2 2 0 0 0-1.93 1.46l-2.35 8.36a.25.25 0 0 1-.48 0L9.24 2.18a.25.25 0 0 0-.48 0l-2.35 8.36A2 2 0 0 1 4.49 12H2" />,
  cpu: () => (
    <>
      <rect width="16" height="16" x="4" y="4" rx="2" /><rect width="6" height="6" x="9" y="9" rx="1" />
      <path d="M15 2v2" /><path d="M15 20v2" /><path d="M2 15h2" /><path d="M2 9h2" /><path d="M20 15h2" />
      <path d="M20 9h2" /><path d="M9 2v2" /><path d="M9 20v2" />
    </>
  ),
  "memory-stick": () => (
    <>
      <path d="M6 19v-3" /><path d="M10 19v-3" /><path d="M14 19v-3" /><path d="M18 19v-3" /><path d="M8 11V9" />
      <path d="M16 11V9" /><path d="M12 11V9" /><path d="M2 15h20" />
      <path d="M2 7a2 2 0 0 1 2-2h16a2 2 0 0 1 2 2v1.1a2 2 0 0 0 0 3.837V17a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2v-5.1a2 2 0 0 0 0-3.837Z" />
    </>
  ),
};

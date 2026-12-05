// Lucide icons the first-party plugins declare as their manifest `icon` (a plugin's tile in
// Settings, the Marketplace and Home) that the table has no other use for; spread into Icon.tsx's table.

import type { JSX } from "solid-js";

/** The icon of a plugin that declares none, or whose icon is a path the shell cannot draw. */
export const DEFAULT_PLUGIN_ICON = "puzzle";

/**
 * The Lucide name a plugin's tile draws for its manifest `icon` when it has no logo image: the
 * name itself, or the puzzle when none is declared or it is a plugin-relative `.svg` path (the
 * shell has no loader for a plugin's own SVG as an icon yet).
 */
export function pluginIconName(icon: string | null | undefined): string {
  const name = icon?.trim();
  if (!name || name.includes("/") || name.includes("\\") || name.toLowerCase().endsWith(".svg")) return DEFAULT_PLUGIN_ICON;
  return name;
}

export const PLUGIN_ICON_DRAWINGS: Record<string, () => JSX.Element> = {
  sparkles: () => (
    <>
      <path d="M9.937 15.5A2 2 0 0 0 8.5 14.063l-6.135-1.582a.5.5 0 0 1 0-.962L8.5 9.936A2 2 0 0 0 9.937 8.5l1.582-6.135a.5.5 0 0 1 .963 0L14.063 8.5A2 2 0 0 0 15.5 9.937l6.135 1.581a.5.5 0 0 1 0 .964L15.5 14.063a2 2 0 0 0-1.437 1.437l-1.582 6.135a.5.5 0 0 1-.963 0z" />
      <path d="M20 3v4" /><path d="M22 5h-4" /><path d="M4 17v2" /><path d="M5 18H3" />
    </>
  ),
  workflow: () => (
    <>
      <rect width="8" height="8" x="3" y="3" rx="2" /><path d="M7 11v4a2 2 0 0 0 2 2h4" /><rect width="8" height="8" x="13" y="13" rx="2" />
    </>
  ),
  container: () => (
    <>
      <path d="M22 7.7c0-.6-.4-1.2-.8-1.5l-6.3-3.9a1.72 1.72 0 0 0-1.7 0l-10.3 6c-.5.2-.9.8-.9 1.4v6.6c0 .5.4 1.2.8 1.5l6.3 3.9a1.72 1.72 0 0 0 1.7 0l10.3-6c.5-.3.9-1 .9-1.5Z" />
      <path d="M10 21.9V14L2.1 9.1" /><path d="m10 14 11.9-6.9" /><path d="M14 19.8v-8.1" /><path d="M18 17.5V9.4" />
    </>
  ),
  "pen-tool": () => (
    <>
      <path d="M15.707 21.293a1 1 0 0 1-1.414 0l-1.586-1.586a1 1 0 0 1 0-1.414l5.586-5.586a1 1 0 0 1 1.414 0l1.586 1.586a1 1 0 0 1 0 1.414z" />
      <path d="m18 13-1.375-6.874a1 1 0 0 0-.746-.776L3.235 2.028a1 1 0 0 0-1.207 1.207L5.35 15.879a1 1 0 0 0 .776.746L13 18" />
      <path d="m2.3 2.3 7.286 7.286" /><circle cx="11" cy="11" r="2" />
    </>
  ),
  cog: () => (
    <>
      <path d="M11 10.27 7 3.34" /><path d="m11 13.73-4 6.93" /><path d="M12 22v-2" /><path d="M12 2v2" /><path d="M14 12h8" />
      <path d="m17 20.66-1-1.73" /><path d="m17 3.34-1 1.73" /><path d="M2 12h2" /><path d="m20.66 17-1.73-1" />
      <path d="m20.66 7-1.73 1" /><path d="m3.34 17 1.73-1" /><path d="m3.34 7 1.73 1" />
      <circle cx="12" cy="12" r="2" /><circle cx="12" cy="12" r="8" />
    </>
  ),
  "dice-5": () => (
    <>
      <rect width="18" height="18" x="3" y="3" rx="2" ry="2" />
      <path d="M16 8h.01" /><path d="M8 8h.01" /><path d="M8 16h.01" /><path d="M16 16h.01" /><path d="M12 12h.01" />
    </>
  ),
};

// Lucide's zoom icons, for a drawing's toolbar (ui/lib/diagrams/DiagramViewer.tsx); spread into
// Icon.tsx's table.

import type { JSX } from "solid-js";

export const ZOOM_ICONS: Record<string, () => JSX.Element> = {
  "maximize-2": () => (
    <>
      <path d="M15 3h6v6" /><path d="m21 3-7 7" /><path d="m3 21 7-7" /><path d="M9 21H3v-6" />
    </>
  ),
  "minimize-2": () => (
    <>
      <path d="m14 10 7-7" /><path d="M20 10h-6V4" /><path d="m3 21 7-7" /><path d="M4 14h6v6" />
    </>
  ),
  "zoom-in": () => (
    <>
      <circle cx="11" cy="11" r="8" /><path d="m21 21-4.3-4.3" /><path d="M11 8v6" /><path d="M8 11h6" />
    </>
  ),
  "zoom-out": () => (
    <>
      <circle cx="11" cy="11" r="8" /><path d="m21 21-4.3-4.3" /><path d="M8 11h6" />
    </>
  ),
  scan: () => (
    <>
      <path d="M3 7V5a2 2 0 0 1 2-2h2" /><path d="M17 3h2a2 2 0 0 1 2 2v2" /><path d="M21 17v2a2 2 0 0 1-2 2h-2" /><path d="M7 21H5a2 2 0 0 1-2-2v-2" />
    </>
  ),
};

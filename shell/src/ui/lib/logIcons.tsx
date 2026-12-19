// Lucide's icons of the log widget's toolbar and find bar (src/log): filter, timestamps, wrap, and
// find's options; with arrow-down-to-line's twin, a conversation's Go to the top (ui/dock/ScrollEnds.tsx).
// Spread into Icon.tsx's table.

import type { JSX } from "solid-js";

export const LOG_ICONS: Record<string, () => JSX.Element> = {
  "arrow-up-to-line": () => (
    <>
      <path d="M5 3h14" /><path d="m18 13-6-6-6 6" /><path d="M12 7v14" />
    </>
  ),
  funnel: () => <path d="M10 20a1 1 0 0 0 .553.895l2 1A1 1 0 0 0 14 21v-7a2 2 0 0 1 .517-1.341L21.74 4.67A1 1 0 0 0 21 3H3a1 1 0 0 0-.742 1.67l7.225 7.989A2 2 0 0 1 10 14z" />,
  clock: () => (
    <>
      <circle cx="12" cy="12" r="10" /><path d="M12 6v6l4 2" />
    </>
  ),
  "wrap-text": () => (
    <>
      <path d="m16 16-2 2 2 2" /><path d="M3 12h15a3 3 0 1 1 0 6h-4" /><path d="M3 18h7" /><path d="M3 6h18" />
    </>
  ),
  "case-sensitive": () => (
    <>
      <path d="m3 15 4-8 4 8" /><path d="M4 13h6" /><circle cx="18" cy="12" r="3" /><path d="M21 9v6" />
    </>
  ),
  "whole-word": () => (
    <>
      <circle cx="7" cy="12" r="3" /><path d="M10 9v6" /><circle cx="17" cy="12" r="3" /><path d="M14 7v8" />
      <path d="M22 17v1c0 .5-.5 1-1 1H3c-.5 0-1-.5-1-1v-1" />
    </>
  ),
  regex: () => (
    <>
      <path d="M17 3v10" /><path d="m12.67 5.5 8.66 5" /><path d="m12.67 10.5 8.66-5" />
      <path d="M9 17a2 2 0 0 0-2-2H5a2 2 0 0 0-2 2v2a2 2 0 0 0 2 2h2a2 2 0 0 0 2-2v-2z" />
    </>
  ),
};

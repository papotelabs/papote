// Lucide's state icons, for a run's or a task's state (running, succeeded, failed, stopped): spread
// into Icon.tsx's table.

import type { JSX } from "solid-js";

export const STATUS_ICONS: Record<string, () => JSX.Element> = {
  loader: () => (
    <>
      <path d="M12 2v4" /><path d="m16.2 7.8 2.9-2.9" /><path d="M18 12h4" /><path d="m16.2 16.2 2.9 2.9" />
      <path d="M12 18v4" /><path d="m4.9 19.1 2.9-2.9" /><path d="M2 12h4" /><path d="m4.9 4.9 2.9 2.9" />
    </>
  ),
  "circle-check": () => (
    <>
      <circle cx="12" cy="12" r="10" /><path d="m9 12 2 2 4-4" />
    </>
  ),
  "circle-x": () => (
    <>
      <circle cx="12" cy="12" r="10" /><path d="m15 9-6 6" /><path d="m9 9 6 6" />
    </>
  ),
  "circle-stop": () => (
    <>
      <circle cx="12" cy="12" r="10" /><rect x="9" y="9" width="6" height="6" rx="1" />
    </>
  ),
};

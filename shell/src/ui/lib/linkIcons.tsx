// Lucide's icons for the shell's own links: `map-pin`, a `show:` link's chip (wiki: Show links).
// Spread into Icon.tsx's table.

import type { JSX } from "solid-js";

export const LINK_ICONS: Record<string, () => JSX.Element> = {
  "map-pin": () => (
    <>
      <path d="M20 10c0 4.993-5.539 10.193-7.399 11.799a1 1 0 0 1-1.202 0C9.539 20.193 4 14.993 4 10a8 8 0 0 1 16 0" />
      <circle cx="12" cy="10" r="3" />
    </>
  ),
};

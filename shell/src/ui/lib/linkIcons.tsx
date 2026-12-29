// Lucide's icons for the shell's own links: `map-pin`, a `show:` link's chip (wiki: Show links),
// and `external-link`, what opens in the person's browser (an MCP server's sign-in).
// Spread into Icon.tsx's table.

import type { JSX } from "solid-js";

export const LINK_ICONS: Record<string, () => JSX.Element> = {
  "external-link": () => (
    <>
      <path d="M15 3h6v6" /><path d="M10 14 21 3" /><path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6" />
    </>
  ),
  "map-pin": () => (
    <>
      <path d="M20 10c0 4.993-5.539 10.193-7.399 11.799a1 1 0 0 1-1.202 0C9.539 20.193 4 14.993 4 10a8 8 0 0 1 16 0" />
      <circle cx="12" cy="10" r="3" />
    </>
  ),
};

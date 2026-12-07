// Icons of the SDK's icon catalogue (`ICON_CATALOGUE`, packages/plugin/src/forms.ts) that the shell
// did not draw yet: a terminal profile's and a server's. Lucide's drawings; spread into Icon.tsx's
// table, and a test holds every catalogue name drawn.

import type { JSX } from "solid-js";

export const FORM_ICONS: Record<string, () => JSX.Element> = {
  terminal: () => (
    <>
      <polyline points="4 17 10 11 4 5" /><line x1="12" x2="20" y1="19" y2="19" />
    </>
  ),
  server: () => (
    <>
      <rect width="20" height="8" x="2" y="2" rx="2" ry="2" /><rect width="20" height="8" x="2" y="14" rx="2" ry="2" />
      <line x1="6" x2="6.01" y1="6" y2="6" /><line x1="6" x2="6.01" y1="18" y2="18" />
    </>
  ),
  cloud: () => <path d="M17.5 19H9a7 7 0 1 1 6.71-9h1.79a4.5 4.5 0 1 1 0 9Z" />,
  database: () => (
    <>
      <ellipse cx="12" cy="5" rx="9" ry="3" /><path d="M3 5V19A9 3 0 0 0 21 19V5" /><path d="M3 12A9 3 0 0 0 21 12" />
    </>
  ),
  code: () => (
    <>
      <polyline points="16 18 22 12 16 6" /><polyline points="8 6 2 12 8 18" />
    </>
  ),
};

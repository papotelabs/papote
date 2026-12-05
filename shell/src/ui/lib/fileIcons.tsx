// Lucide's file icons (download: Export conversation, ui/dock/ConversationMenu.tsx); spread into
// Icon.tsx's table.

import type { JSX } from "solid-js";

export const FILE_ICONS: Record<string, () => JSX.Element> = {
  download: () => (
    <>
      <path d="M12 15V3" /><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4" /><path d="m7 10 5 5 5-5" />
    </>
  ),
};

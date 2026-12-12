// The shell's one clipboard guard for `secret` cards (state/secretReveal.ts), on the browser's
// clipboard: it lives as long as the app, so leaving a conversation does not cancel a clear.

import { createClipboardGuard, sha256 } from "./secretReveal";

export const secretClipboard = createClipboardGuard(
  {
    write: (text) => navigator.clipboard.writeText(text),
    read: () => navigator.clipboard.readText(),
  },
  sha256,
);

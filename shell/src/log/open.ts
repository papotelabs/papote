// Opening a log's URL outside Papote (wiki: Log widget, "Links"): `https:` through the shell's one
// path for external links (state/external.ts); `http:` on a loopback host (`pnpm dev`'s
// `http://localhost:5173/`) the same way, which only a log allows. The address is checked again
// here, whatever drew the link.

import { isTauri, openExternal, type OpenResult } from "../state/external";
import { logUrlOf } from "./links";

export async function openLogUrl(url: string): Promise<OpenResult> {
  const href = logUrlOf(url);
  if (href === null) return "refused";
  if (href.startsWith("https:")) return openExternal(href);
  if (isTauri()) {
    try {
      const { openUrl } = await import("@tauri-apps/plugin-opener");
      await openUrl(href);
      return "tauri";
    } catch (err: unknown) {
      // The opener's capability allows `https://*` only so far: a loopback `http:` needs it widened.
      console.error("The link could not be opened in the system browser:", err instanceof Error ? err.message : String(err));
      return "failed";
    }
  }
  window.open(href, "_blank", "noopener,noreferrer");
  return "browser";
}

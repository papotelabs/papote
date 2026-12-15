// Opening a log's URL outside Papote (wiki: Log widget, "Links"): `https:`, and `http:` on a
// loopback host only (`pnpm dev`'s `http://localhost:5173/`), through the shell's one path for
// external links (state/external.ts). The address is checked here, whatever drew the link: the
// desktop opener's capability allows any `http:` host since a note's links open them (wiki:
// Automated notes, "Links in a note"), so the loopback rule is this check's alone (`logUrlOf`).

import { openExternal, type OpenResult } from "../state/external";
import { logUrlOf } from "./links";

export async function openLogUrl(url: string): Promise<OpenResult> {
  const href = logUrlOf(url);
  if (href === null) return "refused";
  // `http` is allowed only for what `logUrlOf` passed: a loopback host.
  return openExternal(href, { http: href.startsWith("http:") });
}

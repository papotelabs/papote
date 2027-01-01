// Opening a log's URL (wiki: Log widget, "Links"): `https:`, and `http:` on a loopback host only
// (`pnpm dev`'s `http://localhost:5173/`), through the shell's one path for web links
// (state/external.ts: the Browser tab when the workspace on screen has it, else the system
// browser; `system` skips the tab). The address is checked here, whatever drew the link: the
// desktop opener's capability allows any `http:` host since a note's links open them (wiki:
// Automated notes, "Links in a note"), so the loopback rule is this check's alone (`logUrlOf`).

import { openExternal, type OpenResult } from "../state/external";
import { serverIsRemote } from "../state/remoteServer";
import { logUrlOf } from "./links";

export async function openLogUrl(url: string, options: { system?: boolean } = {}): Promise<OpenResult> {
  const href = logUrlOf(url);
  if (href === null) return "refused";
  // A loopback address a process printed is the server's machine's: opened here with a remote
  // server it would reach this computer's own port, another program.
  if (href.startsWith("http:") && serverIsRemote()) return "refused";
  // `http` is allowed only for what `logUrlOf` passed: a loopback host.
  return openExternal(href, { http: href.startsWith("http:"), ...(options.system === true ? { system: true } : {}) });
}

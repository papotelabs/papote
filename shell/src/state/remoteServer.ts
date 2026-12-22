// Whether the server the shell talks to is on another machine than the person's screen, which
// decides what stays on offer: an action that takes or gives a path the server uses (a native
// folder picker, "show in the file manager", a loopback link a server process printed) would mix
// the two machines, so it uses the server-side file dialog or is hidden (wiki: Deployment, "never
// assume the same machine"). Things on the person's own screen (screen capture, clipboard, opening
// a public link) are not gated by this.
//
// Reactive: the launch host is a signal (api/launch.ts), so a component that reads this redraws when
// the first launch answers or the address changes. Before any launch the answer is local: nothing
// reaches the server then.

import { launchHost } from "../api/launch";
import { serverPlace } from "./noProvider";

/** True when the shell's server is not on this machine: a `wss://` host, or a browser tab on a remote origin. */
export function serverIsRemote(): boolean {
  const host = launchHost();
  if (host === null) return false;
  return serverPlace({ sidecar: false, host }).kind === "remote";
}

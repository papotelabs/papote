// Whether the server the shell talks to is on another machine than the person's screen, which
// decides what stays on offer: an action that takes or gives a path the server uses (a native
// folder picker, "show in the file manager", a loopback link a server process printed) would mix
// the two machines, so it uses the server-side file dialog or is hidden (wiki: Deployment, "never
// assume the same machine"). Things on the person's own screen (screen capture, clipboard, opening
// a public link) are not gated by this. Plugin code that runs in the shell's own window is gated by
// it too (state/pageCode.ts).
//
// The host name alone does not decide it: the app accepts `https://127.0.0.1` as a remote backend (an
// SSH tunnel). It is remote when the app's launch says so, when the launch host is not loopback, or
// when the page is a browser tab on a non-loopback origin (before any launch too).
//
// Reactive: the launch host and the launch's `remote` flag are signals (api/launch.ts), so a
// component that reads this redraws when the first launch answers or the address changes. Before
// any launch, a desktop window is local: nothing reaches the server then.

import { isBrowserMode, isLoopbackHost, launchHost, launchSaysRemote } from "../api/launch";
import { serverPlace } from "./noProvider";

/** True when the shell's server is not on this machine: the app said so, a non-loopback host, or a browser tab on a remote origin. */
export function serverIsRemote(): boolean {
  if (isBrowserMode() && typeof location !== "undefined" && !isLoopbackHost(location.hostname)) return true;
  const host = launchHost();
  if (host === null) return false;
  return serverPlace({ sidecar: false, host, remote: launchSaysRemote() }).kind === "remote";
}

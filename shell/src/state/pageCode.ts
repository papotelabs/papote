// Whether code a plugin supplies may run, or its CSS be added, in the shell's own window: a power
// plugin's interface modules and styles, `ui.replace` and `ui.inject`, page-runtime views, and an
// unsandboxed frame. That code has the shell's origin: in a browser tab it can read the session, in
// the desktop app it can call Tauri's commands (screen capture, repointing the app at another server).
// With a local sidecar the plugins are the person's own. With a remote server they come from another
// machine, so none of it runs: not in a browser tab (framesAvailable's rule), and not in the app while
// it is connected to a remote server (`serverIsRemote`).
//
// Each path asks here at the point it runs or draws, never once at a mount: the page's mode is
// decided at boot (api/launch.ts) and the server's place comes from the launch, which only the app
// and the shell's own code set. Page code and a server message change neither.

import { isBrowserMode } from "../api/launch";
import { serverIsRemote } from "./remoteServer";

/** True when a plugin's code may run in the shell's own window: no browser tab, no remote server. Reactive. */
export function pageCodeAllowed(): boolean {
  return !isBrowserMode() && !serverIsRemote();
}

/** Why page code is off, for the notice: in a browser tab, or in the app while connected to a remote server. */
export function pageCodeOffBecause(): "browser" | "remote" {
  return isBrowserMode() ? "browser" : "remote";
}

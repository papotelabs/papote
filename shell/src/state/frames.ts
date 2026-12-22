// The page's render frames (plugins/frameHost.ts), made on the first fenced block a plugin draws
// (`shell.fence`, wiki: Diagrams plugin). A frame's module is fetched with `plugin.view`, as a
// view's is. Kept apart from state/plugins.ts so a Markdown block can draw without loading the
// rest of the plugin state.

import { isBrowserMode } from "../api/launch";
import { FrameHost, frameUrl, mountIframe, type DrawRequest, type FrameKey } from "../plugins/frameHost";
import { bmt } from "./browserModeStrings";
import { connection } from "./client";

let frames: FrameHost | null = null;

/**
 * Whether the window may make an iframe. Not in a browser tab (no app): the server's policy there
 * is `frame-src 'none'`, and the frame's address (`http://papote-frame.localhost/`) is the desktop
 * app's own. Nothing that draws a frame, a fence block, a page view or a frame view, makes one there.
 */
export function framesAvailable(): boolean {
  return !isBrowserMode();
}

/** Draws a fenced block with a plugin's render frame: its SVG text, not yet cleaned. Rejects where there are no frames. */
export function drawInFrame(key: FrameKey, request: DrawRequest): Promise<string> {
  if (!framesAvailable()) return Promise.reject(new Error(bmt("frame.refused")));
  frames ??= new FrameHost(
    {
      load: async (k) => (await connection.request("plugin.view", { workspace: k.workspace, plugin: k.plugin, path: k.frame })).source,
      mount: mountIframe,
      setTimeout: (run, ms) => window.setTimeout(run, ms),
      clearTimeout: (handle) => { window.clearTimeout(handle as number); },
    },
    frameUrl(navigator.userAgent),
  );
  return frames.draw(key, request);
}

/** Stops `plugin`'s frames (in `workspace`, or everywhere): it was reloaded, or its views forgotten. */
export function stopFrames(plugin: string, workspace?: string): void {
  frames?.stopPlugin(plugin, workspace);
}

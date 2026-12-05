// The page's render frames (plugins/frameHost.ts), made on the first fenced block a plugin draws
// (`shell.fence`, wiki: Diagrams plugin). A frame's module is fetched with `plugin.view`, as a
// view's is. Kept apart from state/plugins.ts so a Markdown block can draw without loading the
// rest of the plugin state.

import { FrameHost, frameUrl, mountIframe, type DrawRequest, type FrameKey } from "../plugins/frameHost";
import { connection } from "./client";

let frames: FrameHost | null = null;

/** Draws a fenced block with a plugin's render frame: its SVG text, not yet cleaned. */
export function drawInFrame(key: FrameKey, request: DrawRequest): Promise<string> {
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

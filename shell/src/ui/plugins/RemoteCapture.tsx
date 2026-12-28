// The bridge for `ui-capture` (drawn by ui/lib/capture/Capture.tsx; wiki: Screenshot plugin, "3.
// ui-capture"). The view owns `open`; the widget refuses it unless the plugin's grant, as the core
// serves it (`PluginView.host`), holds what its route needs (capture/route.ts: `capture.window`
// for the window, `capture.screen` for the desktop app's screen, `clipboard.write` for both), and
// the person pressed or typed something just before (the system-wide key counts). It closes itself
// (`open` back to false at once) and tells the view `done` (with a toast saying the picture was
// copied: the modal closed), `cancel` or `error`. No pixel
// crosses to the worker: a key press's picture reaches it as a handle, checked against
// capture/held.ts.

import { copiedToast } from "../../capture/copied";
import { VIEW_ROOT, captureRefusal, lastInput, watchInputs } from "../../capture/grant";
import { heldCaptures } from "../../capture/held";
import { acquire, captureRoute, routeNeeds, type Acquired } from "../../capture/route";
import { decodeScreen } from "../../capture/screen";
import { isTauri } from "../../state/external";
import { tauriBridge } from "../../state/tauriBridge";
import { captureText } from "../../capture/strings";
import { usePlugins } from "../../state/plugins";
import { Capture as LibCapture, windowPicture } from "../lib/capture/Capture";
import { flag, type Part } from "./remoteCtx";
import { pluginOf } from "./viewHelpers";

// The person's inputs are noted from the start, so the first capture can see the press before it.
if (typeof document !== "undefined") watchInputs();

export const Capture: Part = (props) => {
  const plugins = usePlugins(() => props.ctx.workspace);
  const id = () => props.node.id;
  // A handle is good once: it goes with the capture, so the next `open` (a camera press) captures anew.
  const close = () => {
    props.ctx.rt.tree.local(id(), "open", false);
    props.ctx.rt.tree.local(id(), "handle", undefined);
  };
  const host = () => pluginOf(plugins().data?.plugins, props.ctx.plugin)?.host;
  // Read when a capture starts, not tracked: the props as the view set them for this `open`.
  const route = () => captureRoute({ handle: props.node.props.handle, source: props.node.props.source, desktop: isTauri(), host: host() });
  // The view this capture is in: only the person's presses inside it count (capture/grant.ts).
  let anchor: HTMLElement | undefined;
  const refuse = () => {
    const r = captureRefusal(host(), lastInput(anchor?.closest(VIEW_ROOT) ?? null), performance.now(), routeNeeds(route()));
    if (r === null) return null;
    const message = r.code === "no-permission" ? captureText("error.no-permission", { missing: r.missing ?? "" }) : captureText("error.no-gesture");
    return { code: r.code, message };
  };
  const take = (reveal: (whole: Acquired["whole"]) => void) => acquire(route(), props.node.props.handle, {
    bridge: tauriBridge,
    window: async () => {
      // The screen's fallback: the window needs its own grant.
      if (host()?.includes("capture.window") !== true) throw new Error(captureText("error.no-permission", { missing: "capture.window" }));
      return windowPicture();
    },
    decode: decodeScreen,
    claim: (handle) => heldCaptures.claim(props.ctx.workspace, props.ctx.plugin, handle),
  }, reveal);
  return (
    <>
      <span hidden data-capture-anchor="" ref={(el) => { anchor = el; }} />
      <LibCapture
      acquire={take}
      open={flag(props.node.props.open)}
      refuse={refuse}
      onDone={() => {
        close();
        // The modal is gone: the toast is what says the picture is on the clipboard.
        copiedToast(pluginOf(plugins().data?.plugins, props.ctx.plugin)?.name ?? props.ctx.plugin);
        props.ctx.rt.event(id(), "done", { copied: true });
      }}
      onCancel={(reason) => {
        close();
        props.ctx.rt.event(id(), "cancel", { reason });
      }}
      onError={(code, message) => {
        if (code !== "clipboard-failed") close();
        props.ctx.rt.event(id(), "error", { code, message });
      }}
      />
    </>
  );
};

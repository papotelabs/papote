// The short empty state a plugin's page view or frame view shows in a browser tab, where the
// server's policy allows no frame (state/frames.ts `framesAvailable`).

import { onMount } from "solid-js";
import { bmt } from "../../state/browserModeStrings";
import { Empty } from "../lib";

export function BrowserUnavailable(props: { what: "view" | "frame"; pluginName?: string; onUnavailable?: (reason: string) => void }) {
  // A replacement is told, so it shows the shell's own view instead.
  onMount(() => { props.onUnavailable?.(bmt("view.reason", { plugin: props.pluginName ?? "" })); });
  return (
    <div data-view-state="unavailable" data-browser-unavailable={props.what}>
      <Empty
        level={3}
        title={bmt(props.what === "view" ? "view.title" : "frame.title")}
        text={props.what === "view" ? bmt("view.text", { plugin: props.pluginName ?? "" }) : bmt("frame.text")}
      />
    </div>
  );
}

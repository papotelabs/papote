// The short empty state a plugin's page view or frame view shows where plugin code may not run in
// Papote's own window: in a browser tab (the server's policy allows no frame, state/frames.ts
// `framesAvailable`), and in the desktop app while it is connected to a remote server
// (state/pageCode.ts). The words say which.

import { onMount } from "solid-js";
import { bmt } from "../../state/browserModeStrings";
import { pageCodeOffBecause } from "../../state/pageCode";
import { Empty } from "../lib";

export function BrowserUnavailable(props: { what: "view" | "frame"; pluginName?: string; onUnavailable?: (reason: string) => void }) {
  const plugin = () => props.pluginName ?? "";
  const remote = () => pageCodeOffBecause() === "remote";
  // A replacement is told, so it shows the shell's own view instead.
  onMount(() => { props.onUnavailable?.(remote() ? bmt("remote.view.reason", { plugin: plugin() }) : bmt("view.reason", { plugin: plugin() })); });
  const title = () => {
    if (remote()) return bmt(props.what === "view" ? "remote.view.title" : "remote.frame.title");
    return bmt(props.what === "view" ? "view.title" : "frame.title");
  };
  const text = () => {
    if (remote()) return props.what === "view" ? bmt("remote.view.text", { plugin: plugin() }) : bmt("remote.frame.text");
    return props.what === "view" ? bmt("view.text", { plugin: plugin() }) : bmt("frame.text");
  };
  return (
    <div data-view-state="unavailable" data-browser-unavailable={props.what}>
      <Empty level={3} title={title()} text={text()} />
    </div>
  );
}

// A plugin view's failure in its slot, with Reload and Investigate: the same line for a worker view
// (RemoteView) and a page view (PageView), on one line for a status item.

import type { JSX } from "solid-js";
import { Show } from "solid-js";
import { InvestigateButton } from "../InvestigateButton";
import { Button, Glyph } from "../lib";
import { VIEW_FAILED, VIEW_FAILED_COMPACT } from "./viewLook";

export function ViewFailed(props: {
  pluginName: string;
  reason: string;
  compact?: boolean;
  onReload: () => void;
  /** Shown under the line (a card's fallback text). */
  failed?: JSX.Element;
  /** The plugin's id, for Investigate. */
  plugin?: string;
  /** Which view failed (its slot and id), for Investigate. */
  view?: string;
}) {
  const shownAt = new Date();
  return (
    <div class={props.compact ? VIEW_FAILED_COMPACT : VIEW_FAILED} role="alert" title={props.reason}>
      <span>
        <Glyph name="triangle-alert" /> {props.pluginName}'s view failed
        <Show when={!props.compact}>: {props.reason}</Show>
      </span>
      <Button data-action="reload-view" onPress={() => { props.onReload(); }}>
        Reload
      </Button>
      <InvestigateButton
        context={() => ({
          surface: "view-failed",
          message: `${props.pluginName}'s view failed: ${props.reason}`,
          ...(props.plugin === undefined ? {} : { plugin: props.plugin }),
          details: { "Plugin name": props.pluginName, ...(props.view === undefined ? {} : { View: props.view }) },
          at: shownAt,
        })}
      />
      <Show when={props.failed}>{props.failed}</Show>
    </div>
  );
}

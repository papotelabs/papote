// A plugin view's failure in its slot, with Reload and Investigate: the same line for a worker view
// (RemoteView) and a page view (PageView), on one line for a status item. In the top bar
// (`inBar`), which has no room for a line: a warning icon with a menu (BarViewFailed.tsx).

import type { JSX } from "solid-js";
import { Show } from "solid-js";
import type { ErrorContext } from "../../state/investigate";
import { InvestigateButton } from "../InvestigateButton";
import { Button, Glyph } from "../lib";
import { BarViewFailed } from "./BarViewFailed";
import { VIEW_FAILED, VIEW_FAILED_COMPACT } from "./viewLook";

export function ViewFailed(props: {
  pluginName: string;
  reason: string;
  compact?: boolean;
  /** Drawn in the top bar: the icon and its menu, once per plugin view. */
  inBar?: boolean;
  onReload: () => void;
  /** Shown under the line (a card's fallback text). */
  failed?: JSX.Element;
  /** The plugin's id, for Investigate. */
  plugin?: string;
  /** Which view failed (its slot and id), for Investigate. */
  view?: string;
  /** The view's path in its plugin: with the plugin, what the top bar shows one failure for. */
  path?: string;
}) {
  const shownAt = new Date();
  const context = (): ErrorContext => ({
    surface: "view-failed",
    message: `${props.pluginName}'s view failed: ${props.reason}`,
    ...(props.plugin === undefined ? {} : { plugin: props.plugin }),
    details: { "Plugin name": props.pluginName, ...(props.view === undefined ? {} : { View: props.view }) },
    at: shownAt,
  });
  return (
    <Show
      when={props.inBar}
      fallback={
        <div class={props.compact ? VIEW_FAILED_COMPACT : VIEW_FAILED} role="alert" title={props.reason}>
          <span>
            <Glyph name="triangle-alert" /> {props.pluginName}'s view failed
            <Show when={!props.compact}>: {props.reason}</Show>
          </span>
          <Button data-action="reload-view" onPress={() => { props.onReload(); }}>
            Reload
          </Button>
          <InvestigateButton context={context} />
          <Show when={props.failed}>{props.failed}</Show>
        </div>
      }
    >
      <BarViewFailed
        pluginName={props.pluginName}
        reason={props.reason}
        failureKey={`${props.plugin ?? props.pluginName}\n${props.path ?? props.view ?? ""}`}
        onReload={() => { props.onReload(); }}
        context={context}
      />
    </Show>
  );
}

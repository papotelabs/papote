// A plugin view's failure in the top bar: a warning icon button, named for whose view failed and
// why (its tooltip says the same), that opens a menu with Reload and Investigate, what the
// failure line offers in the other slots (ViewFailed.tsx). Said once to a screen reader when it
// appears. Drawn once per plugin view, however many of the bar's items it failed in, and its
// Reload starts them all again (barFailure.ts).

import { Show, createSignal } from "solid-js";
import { messageOf } from "../../state/client";
import { investigate, type ErrorContext } from "../../state/investigate";
import { ivs } from "../../state/investigateStrings";
import { pl } from "../../state/pluginLifeStrings";
import { TB_ICON } from "../frame/topbarLook";
import { IconButton, Menu, MenuItem } from "../lib";
import { claimBarFailure } from "./barFailure";

export function BarViewFailed(props: {
  pluginName: string;
  reason: string;
  /** The plugin and the view that failed: one failure shows per key. */
  failureKey: string;
  onReload: () => void;
  /** The error's context, for Investigate. */
  context: () => ErrorContext;
}) {
  // eslint-disable-next-line solid/reactivity -- a failure is drawn anew for each failed view: its key does not change
  const claim = claimBarFailure(props.failureKey, () => { props.onReload(); });
  const [open, setOpen] = createSignal(false);
  const [button, setButton] = createSignal<HTMLButtonElement>();
  /** Why Investigate could not start, said in the failure's place. */
  const [problem, setProblem] = createSignal<string | null>(null);
  const label = () => pl("view.failed", { plugin: props.pluginName, reason: props.reason });
  const start = () => {
    setProblem(null);
    investigate(props.context()).catch((err: unknown) => { setProblem(ivs("button.failed", { message: messageOf(err) })); });
  };
  return (
    <Show when={claim.shown()}>
      <IconButton
        ref={setButton}
        icon="triangle-alert"
        tone="danger"
        class={TB_ICON}
        label={label()}
        title={problem() ?? label()}
        data-action="view-failed-menu"
        onPress={() => setOpen(!open())}
      />
      <span class="sr-only" role="alert" data-part="view-failed-said">{problem() ?? label()}</span>
      {/* The menu sets the button's aria-haspopup and aria-expanded. */}
      <Menu open={open()} anchor={button()} label={pl("view.failedMenu", { plugin: props.pluginName })} data-menu="view-failed" onClose={() => setOpen(false)}>
        <MenuItem icon="refresh-cw" label={pl("state.reload")} data-action="reload-view" onSelect={claim.reloadAll} />
        <MenuItem icon="search" label={ivs("button")} title={ivs("button.title")} data-action="investigate" onSelect={start} />
      </Menu>
    </Show>
  );
}

// "Ask the Settings agent", above Settings' side list (mockup settings/redo, "Settings frame"): a
// chip that starts a new conversation of the workspace with the Settings agent
// (state/settingsAgent.ts), opened over the page with its composer empty and focused. Drawn only
// with a workspace to start it in.

import { Show, createSignal } from "solid-js";
import { askSettingsAgent } from "../../state/settingsAgent";
import { Chip } from "../lib";
import { SIDENAV_ASK } from "./look";
import { sv } from "./settingsViewStrings";

export function AskSettingsAgent(props: { workspace: string | null }) {
  const [starting, setStarting] = createSignal(false);
  /** One conversation a click: the chip is off until the first is created or refused. */
  const ask = async (workspace: string) => {
    if (starting()) return;
    setStarting(true);
    try {
      await askSettingsAgent(workspace);
    } finally {
      setStarting(false);
    }
  };
  return (
    <Show when={props.workspace}>
      {(workspace) => (
        <Chip
          class={SIDENAV_ASK}
          icon="bot"
          tone="primary"
          title={sv("ask.title")}
          disabled={starting()}
          data-part="ask-settings-agent"
          onPress={() => { void ask(workspace()); }}
        >
          {sv("ask.label")}
        </Chip>
      )}
    </Show>
  );
}

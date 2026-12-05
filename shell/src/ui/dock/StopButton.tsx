// ■ Stop in the conversation's header (core-cards.html, app-shell-workspace.html): the only way
// to stop a turn, whatever card is open. Shown while the turn runs or waits on a card.

import type { Conversation } from "@bindings/Conversation";
import { Show, createSignal } from "solid-js";
import { messageOf, stopConversation } from "../../state/client";
import { canStop } from "../../state/stop";
import { Button } from "../lib";

export function StopButton(props: { conversation: Conversation; onError: (message: string | null) => void }) {
  const [busy, setBusy] = createSignal(false);

  const stop = async (button: HTMLButtonElement) => {
    if (busy()) return;
    // The button goes once the conversation is back to "your turn": keep focus in the pane.
    const composer = button.closest(".cv")?.querySelector<HTMLTextAreaElement>("textarea");
    setBusy(true);
    props.onError(null);
    try {
      await stopConversation(props.conversation.id);
      composer?.focus();
    } catch (error) {
      props.onError(`The turn could not be stopped: ${messageOf(error)}`);
    } finally {
      setBusy(false);
    }
  };

  return (
    <Show when={canStop(props.conversation.state)}>
      <Button
        emphasis="low"
        title="Stops the turn: the only way to stop, whatever card is open"
        data-action="stop-turn"
        disabled={busy()}
        aria-busy={busy()}
        onPress={(e) => void stop(e.currentTarget)}
      >
        <span aria-hidden="true">■</span> Stop
      </Button>
    </Show>
  );
}

// The buttons of a plugin's `confirm.ask` card with `choices` (wiki: Git plugin, Core: a plugin
// card that answers; mockup git-worktrees page 10): one per choice, the first as primary, in place
// of Confirm. A choice that names an end action of the conversation's working-folder filler (the
// same plugin) opens the end dialog on this card, which answers it once confirmed; any other choice
// answers the card at once with its `pick`. Cancel is ConfirmationCard's Decline.

import type { Card } from "@bindings/Card";
import type { CardAnswer } from "@bindings/CardAnswer";
import type { PluginChoice } from "@bindings/PluginChoice";
import { For, Show } from "solid-js";
import { useConversation } from "../../state/client";
import { endActionOfChoice, openEnd, useEndActionState } from "../../state/conversationEnd";
import { et } from "../../state/endStrings";
import { Button } from "../lib";
import { FORM_ERROR } from "../look";

type ConfirmationRecord = Extract<Card, { kind: "confirmation" }>;

/** A card's choices; empty for a card without. */
export function choicesOf(card: ConfirmationRecord): PluginChoice[] {
  return card.data.choices ?? [];
}

/** The settled line of a card picked from its choices: the choice's title (its id when unlisted), then the action. */
export function pickedText(card: ConfirmationRecord, pick: string): string {
  const choice = choicesOf(card).find((c) => c.id === pick)?.title ?? pick;
  return et("picked.action", { choice, action: card.data.action });
}

export function ConfirmChoices(props: { card: ConfirmationRecord; busy: boolean; send: (answer: CardAnswer) => void }) {
  const snapshot = useConversation(() => props.card.conversationId);
  const header = () => snapshot().data?.conversation;
  const ends = useEndActionState(() => header() ?? { workspace: null });
  // A plugin's choice may be an end action: until the conversation and its plugins are known, it is not answered.
  const undecided = () => props.card.data.source === "plugin" && (header() === undefined || !ends.ready());
  const press = (choice: PluginChoice) => {
    const action = endActionOfChoice(props.card, choice.id, header()?.workingFolder?.plugin, ends.actions());
    if (action !== undefined) openEnd({ conversation: props.card.conversationId, action, card: props.card.id });
    else props.send({ kind: "confirmation", choice: "confirm", pick: choice.id });
  };
  return (
    <>
      <Show when={ends.error()}>
        {(message) => (
          <>
            <p class={FORM_ERROR} role="alert" data-choices-error="">{et("pluginsFailed", { message: message() })}</p>
            <Button emphasis="low" data-action="retry" onPress={ends.retry}>{et("retry")}</Button>
          </>
        )}
      </Show>
      <For each={choicesOf(props.card)}>
      {(choice, i) => (
        <Button
          tone={choice.danger === true ? "danger" : i() === 0 ? "primary" : undefined}
          emphasis={choice.danger === true ? "low" : undefined}
          icon={choice.icon}
          disabled={props.busy || undecided()}
          data-action="choice"
          data-choice={choice.id}
          onPress={() => { press(choice); }}
        >
          {choice.title}
        </Button>
      )}
      </For>
    </>
  );
}

// The buttons of a plugin's `confirm.ask` card with `choices` (wiki: Git plugin, Core: a plugin
// card that answers; mockup git-worktrees page 10): one per choice, the first as primary, in place
// of Confirm. A choice that names an end action of the conversation's working-folder filler (the
// same plugin) opens the end dialog on this card, which answers it once confirmed (an `immediate`
// action answers it at once, state/endNow.ts, its buttons off meanwhile); any other choice
// answers the card at once with its `pick`. Cancel is ConfirmationCard's Decline. In a conversation
// that works in a folder it does not own, such a choice is off (the server refuses it), and a line
// says whose the folder is (state/sharedFolder.ts).

import type { Card } from "@bindings/Card";
import type { CardAnswer } from "@bindings/CardAnswer";
import type { PluginChoice } from "@bindings/PluginChoice";
import type { EndAction } from "@bindings/EndAction";
import { For, Show, createEffect, createMemo } from "solid-js";
import { useConversation } from "../../state/client";
import { endActionOfChoice, useEndActionState } from "../../state/conversationEnd";
import { chooseEnd, endingNow } from "../../state/endNow";
import { endLoses, probeEndSafety } from "../../state/endSafety";
import { et } from "../../state/endStrings";
import { sharedFolderNote } from "../../state/sharedFolder";
import { Button } from "../lib";
import { FORM_ERROR } from "../look";
import { InvestigateError } from "../InvestigateButton";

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
  /** An end action of a folder the conversation does not own: only the folder's owner ends it. */
  const refused = (choice: PluginChoice) =>
    endActionOfChoice(props.card, choice.id, header()?.workingFolder?.plugin, ends.refused()) !== undefined;
  const sharedNote = () => {
    const c = header();
    return c !== undefined && choicesOf(props.card).some(refused) ? sharedFolderNote(c) : null;
  };
  const endOf = (choice: PluginChoice) => endActionOfChoice(props.card, choice.id, header()?.workingFolder?.plugin, ends.actions());
  // A choice that is an end action with a safe title reads as it, not red, once its plan says it
  // loses nothing, as in the menus (state/endSafety.ts); the card's own words until then.
  createEffect(() => {
    const safe = choicesOf(props.card).map(endOf).filter((a) => a?.safeTitle !== undefined);
    if (props.card.status === "pending" && safe.length > 0) probeEndSafety(props.card.conversationId, safe as EndAction[], props.card.id);
  });
  const shown = (choice: PluginChoice): { title: string; icon: string | undefined; danger: boolean; safe: boolean } => {
    const action = endOf(choice);
    if (action?.safeTitle !== undefined && endLoses(props.card.conversationId, action.id, props.card.id) === false) {
      return { title: action.safeTitle, icon: action.safeIcon ?? choice.icon, danger: false, safe: true };
    }
    return { title: choice.title, icon: choice.icon, danger: choice.danger === true, safe: false };
  };
  /** `drawnSafe`: the button wore the safe title when pressed. */
  const press = (choice: PluginChoice, drawnSafe: boolean) => {
    const action = endActionOfChoice(props.card, choice.id, header()?.workingFolder?.plugin, ends.actions());
    if (action !== undefined) chooseEnd({ conversation: props.card.conversationId, action, card: props.card.id }, drawnSafe);
    else props.send({ kind: "confirmation", choice: "confirm", pick: choice.id });
  };
  return (
    <>
      <Show when={ends.error()}>
        {(message) => (
          <>
            <p class={FORM_ERROR} role="alert" data-choices-error="">{et("pluginsFailed", { message: message() })}</p>
            <Button emphasis="low" data-action="retry" onPress={ends.retry}>{et("retry")}</Button>
            <InvestigateError surface="card" area="Confirm card: choices" message={et("pluginsFailed", { message: message() })} details={{ Conversation: props.card.conversationId }} />
          </>
        )}
      </Show>
      <Show when={sharedNote()}>
        {(note) => <p class="m-0 basis-full text-xs text-muted" role="note" data-choices-shared="">{note()}</p>}
      </Show>
      <For each={choicesOf(props.card)}>
      {(choice, i) => {
        // A memo: the press reads the title as drawn, not as the clock would give it then.
        const look = createMemo(() => shown(choice));
        return (
          <Button
            tone={look().danger ? "danger" : i() === 0 ? "primary" : undefined}
            emphasis={look().danger ? "low" : undefined}
            icon={look().icon}
            disabled={props.busy || undecided() || refused(choice) || endingNow(props.card.conversationId)}
            data-action="choice"
            data-choice={choice.id}
            onPress={() => { press(choice, look().safe); }}
          >
            {look().title}
          </Button>
        );
      }}
      </For>
    </>
  );
}

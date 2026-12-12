// The page of Home's full view, `/conversations[?c=<id>]`: the open conversation, the New
// conversation form, or a line asking to pick one; the list is in the panel column on the right
// (decided with the person 2026-11-19; wiki: App shell and workspace, The panel).

import { Match, Switch, createEffect, on, onCleanup } from "solid-js";
import { setPhoneConvo, setStartingNew, startingNew } from "../../state/layout";
import { conversationParam } from "../../state/router";
import { ConversationView } from "./ConversationView";
import { StartForm } from "./StartForm";
import { EmptyState } from "../brand/EmptyState";
import { et } from "../../state/emptyStrings";

export function FullConversation() {
  const open = conversationParam;
  onCleanup(() => setStartingNew(false));
  // Under 768 px one cell shows: the conversation when one is open (or the form), else the list.
  createEffect(on(open, (id) => { setPhoneConvo(id === null && !startingNew()); }));
  const cancel = () => {
    setStartingNew(false);
    setPhoneConvo(true);
  };
  return (
    <Switch>
      <Match when={open()}>
        {(id) => <ConversationView id={id()} frame={null} full />}
      </Match>
      <Match when={startingNew()}>
        <StartForm frame={null} onCancel={cancel} onStarted={() => setStartingNew(false)} />
      </Match>
      <Match when={true}>
        <EmptyState area="page" title={et("conversations.none")} id="cv-none" name="no-conversation-open">
          {et("conversations.noneLine")}
        </EmptyState>
      </Match>
    </Switch>
  );
}

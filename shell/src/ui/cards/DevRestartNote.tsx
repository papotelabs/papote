// The line under an app action's button (Rebuild and restart), on the notification card and its
// bell entry or toast: where the restart is (waiting for the working turns, restarting) and, on
// the card, why the last one was refused, as the card's other errors show (state/devLoop.ts).
// Only the card whose button started the restart (`origin`, its card's id) tells it; another
// restart request's card stays quiet.

import { Match, Show, Switch, createMemo } from "solid-js";
import { restartNoteOf } from "../../state/devLoop";
import { devLoop } from "../../state/devLoopStart";
import { dl } from "../../state/devLoopStrings";
import { AnswerError } from "./parts";

export function DevRestartNote(props: { origin: string | null; error: boolean }) {
  const note = createMemo(() => restartNoteOf(devLoop.state, props.origin));
  return (
    <>
      <Switch>
        <Match when={note().phase === "waiting"}>
          <output class="text-xs text-muted" data-dev-restart="waiting">{dl("act.waiting")}</output>
        </Match>
        <Match when={note().phase === "restarting"}>
          <output class="text-xs text-muted" data-dev-restart="restarting">{dl("act.restarting")}</output>
        </Match>
      </Switch>
      <Show when={props.error}>
        <AnswerError error={note().error === null ? null : dl("act.failed", { message: note().error ?? "" })} />
      </Show>
    </>
  );
}

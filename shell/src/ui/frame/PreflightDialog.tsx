// The pre-flight dialog shared by the actions that stop Papote: the updater's Install and restart
// (mockup settings-general, #preflight) and the dev loop's Rebuild and restart (mockup
// restart-request, #rr-preflight). It lists the conversations whose turn is working in any
// workspace (state/preflightWatch.ts), or says which workspaces could not be read, then offers
// "… when they finish" (the default), "… now" and Cancel. Once none is working (a turn ended while
// it was open), only "… now" is left. The caller decides when it opens and what each choice does.

import { For, Match, Show, Switch, type Accessor } from "solid-js";
import { titleOrUntitled } from "../../state/conversationStrings";
import { preflightWatch } from "../../state/preflightWatch";
import { relativeTime, type RunningConversation } from "../../state/updates";
import { Button, Dialog } from "../lib";
import { GU_CHOICE, GU_PF_SEC, GU_RUN, GU_RUNS } from "../settings/look";
import { CHOICES, DOT_RUN, NMAIN, NMETA, NOTICE } from "../look";

/** The words of one pre-flight, from its own strings file. */
export interface PreflightWords {
  title: string;
  heading: (count: number) => string;
  meta: (conversation: RunningConversation, ago: string) => string;
  unknown: (workspaces: readonly string[]) => string;
  clear: string;
  wait: string;
  /** "Papote waits for {whom}, then …", `whom` being `it`, `both` or `them`. */
  waitNote: (whom: string) => string;
  now: string;
  nowNote: string;
  nowNoteClear: string;
  cancel: string;
}

export interface PreflightDialogProps {
  open: boolean;
  words: PreflightWords;
  now: Accessor<number>;
  /** The dialog's `data-dialog`, and the `data-action` of its two choices. */
  dialog: string;
  actions: { wait: string; now: string };
  onWait: () => void;
  onNow: () => void;
  onClose: () => void;
}

export function PreflightDialog(props: PreflightDialogProps) {
  const running = () => {
    const pf = preflightWatch();
    return pf.kind === "running" ? pf.conversations : null;
  };
  const unreadable = () => {
    const pf = preflightWatch();
    return pf.kind === "unknown" ? pf.workspaces : null;
  };
  const clear = () => preflightWatch().kind === "clear";

  return (
    <Dialog open={props.open} title={props.words.title} size="wide" data-dialog={props.dialog} onClose={() => { props.onClose(); }}>
      <Switch>
        <Match when={running()}>
          {(list) => (
            <section class={GU_PF_SEC} aria-labelledby={`${props.dialog}-run-h`}>
              <h3 id={`${props.dialog}-run-h`}>{props.words.heading(list().length)}</h3>
              <ul class={GU_RUNS}>
                <For each={list()}>
                  {(c) => (
                    <li class={GU_RUN} data-conversation={c.id}>
                      <span class={DOT_RUN} aria-hidden="true" />
                      <span class={NMAIN}>
                        <b>{titleOrUntitled(c.title)}</b>
                        <span class={NMETA}>{props.words.meta(c, relativeTime(c.updatedAt, props.now()))}</span>
                      </span>
                    </li>
                  )}
                </For>
              </ul>
            </section>
          )}
        </Match>
        <Match when={unreadable()}>
          {(names) => <div class={NOTICE} role="note">{props.words.unknown(names())}</div>}
        </Match>
        <Match when={clear()}>
          <output class="text-xs text-muted block">{props.words.clear}</output>
        </Match>
      </Switch>

      <div class={CHOICES}>
        <Show when={!clear()}>
          <div class={GU_CHOICE}>
            <Button size="large" tone="primary" data-action={props.actions.wait} autofocus onPress={() => { props.onWait(); }}>
              {props.words.wait}
            </Button>
            <span class="text-xs text-muted">{props.words.waitNote(waitedFor(running()?.length ?? 0))}</span>
          </div>
        </Show>
        <div class={GU_CHOICE}>
          <Button size="large" tone={clear() ? "primary" : "neutral"} data-action={props.actions.now} onPress={() => { props.onNow(); }}>
            {props.words.now}
          </Button>
          <span class="text-xs text-muted">{clear() ? props.words.nowNoteClear : props.words.nowNote}</span>
        </div>
      </div>
      <div class="flex items-center gap-2">
        <span class="flex-1" />
        <Button size="large" emphasis="low" onPress={() => { props.onClose(); }}>{props.words.cancel}</Button>
      </div>
    </Dialog>
  );
}

/** What "Papote waits for …" names: `it`, `both` or `them`. */
function waitedFor(count: number): string {
  if (count === 1) return "it";
  if (count === 2) return "both";
  return "them";
}

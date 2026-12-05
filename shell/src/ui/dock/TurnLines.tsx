// The live turn's one moving mark (logo mockup, in-app.html screen 5): it heads the turn on the
// agent's name line, waits on a line where the reply will appear, or sits in the running tool's row.
// A wait draws the bubble's ring (TurnMark "wait") from the start, with the time counting live; past 10 s
// its line says "still thinking". A completed turn says how long it took: on its name line when it
// is the last, on a muted line after its last reply when it is not.
// Which place has it is ConversationView's `TurnView`, read from state/turn.ts.

import { Match, Switch, createSignal, onCleanup } from "solid-js";
import { LONG_WAIT_MS, type DoneLine, type TurnLive } from "../../state/turn";
import { elapsedText, tt } from "../../state/turnStrings";
import { TurnMark } from "../brand/TurnMark";
import * as L from "./look";

/** What the messages of a conversation read of its turns. */
export interface TurnView {
  /** The agent's name, for its lines. */
  agent: () => string;
  /** Whether a message is the first reply of its turn, which carries the name line. */
  isHead: (message: string) => boolean;
  live: () => TurnLive;
  /** How long the completed turn a message heads (`head`) or ends (`tail`) took, from its record. */
  done: (message: string) => DoneLine | undefined;
}

/** Milliseconds since `since` (since mounting when null), counting every second while mounted. */
function createElapsed(since: () => number | null): () => number {
  const mounted = Date.now();
  const [now, setNow] = createSignal(mounted);
  const timer = setInterval(() => { setNow(Date.now()); }, 1000);
  onCleanup(() => { clearInterval(timer); });
  return () => Math.max(0, now() - (since() ?? mounted));
}

/** The name line of the turn `message` opens: with the mark while the mark is here. */
export function TurnHead(props: { message: string; turn: TurnView }) {
  const live = () => props.turn.live();
  const thinking = () => { const l = live(); return l.kind === "thinking" && l.head && l.at === props.message ? l : false; };
  const writing = () => { const l = live(); return l.kind === "writing" && l.head === props.message; };
  const failed = () => { const l = live(); return l.kind === "error" && l.head === props.message; };
  const done = () => { const d = props.turn.done(props.message); return d?.place === "head" ? d : false; };
  return (
    <Switch fallback={<p class={L.TURN_WHO} data-turn-head>{props.turn.agent()}</p>}>
      <Match when={thinking()}>{(l) => <WaitLine agent={props.turn.agent()} since={l().since} />}</Match>
      <Match when={writing()}>
        <p class={L.TURN_WHO} data-turn-head="writing"><TurnMark state="writing" />{props.turn.agent()}</p>
      </Match>
      <Match when={failed()}>
        <p class={L.TURN_WHO} data-turn-head="error">
          <TurnMark state="error" />{props.turn.agent()}<span class="sr-only">{tt("failed")}</span>
        </p>
      </Match>
      <Match when={done()}>
        {(d) => (
          <p class={L.TURN_WHO} data-turn-head="done">
            <TurnMark state="done" />{tt("done", { agent: props.turn.agent(), elapsed: elapsedText(d().ms) })}
          </p>
        )}
      </Match>
    </Switch>
  );
}

/** "<Agent> is thinking · 3 sec", "is still thinking" past 10 s: the wait mark at 16 px. */
export function WaitLine(props: { agent: string; since: number | null }) {
  const elapsed = createElapsed(() => props.since);
  const long = () => elapsed() >= LONG_WAIT_MS;
  return (
    <p class={L.TURN_WHO} data-turn-wait={long() ? "long" : "short"}>
      <TurnMark state="wait" />
      {tt(long() ? "thinkingLong" : "thinking", { agent: props.agent, elapsed: elapsedText(elapsed()) })}
    </p>
  );
}

/** "Done · 41 sec", muted, after the last reply of a completed turn that is not the last. */
export function DoneTail(props: { ms: number }) {
  return <p class={L.DONE_TAIL} data-turn-done>{tt("doneTail", { elapsed: elapsedText(props.ms) })}</p>;
}

/**
 * A tool that runs: its row with the wait mark (14 px, so the row keeps its height) and
 * its time, from `since` (the call's start; null: from when the row mounted).
 */
export function RunningStep(props: { tool: string; name: string; since: number | null }) {
  const elapsed = createElapsed(() => props.since);
  return (
    <div class={L.STEP_LIVE} data-tool={props.tool} data-step="running">
      <TurnMark state="wait" size={14} />
      <span class="sr-only">{tt("tool.running")}</span>
      {props.name}
      <span class={L.STEP_ELAPSED}>{elapsedText(elapsed())}</span>
    </div>
  );
}

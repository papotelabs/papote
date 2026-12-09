// The veil over a conversation being compacted (mockup: .papote/mockups/conversation/compacting,
// "Full veil with elapsed and Hide (C)"; state/conversationCompact.ts). `Veiled` holds the messages
// and the composer of the conversation's pane; while a compaction of it runs, a black layer covers
// both, with the wait mark, "Compacting the conversation…", what is summarised and for how long,
// and a bar that slides (a compaction reports no progress). The pane's head stays out of it: its
// chip says "Compacting…", and Stop and ⋯ stay usable. What the veil covers is `inert`.
// "Hide veil to read" lifts it for this compaction: the messages scroll and read again, the
// composer stays held (inert, dimmed), and one line above it keeps the time and brings the veil back.
// The veil is a polite status region that stays in the page, so it is announced when it comes; its
// clock is a timer of its own, so a second passing is not announced.

import { Show, createEffect, createSignal, onCleanup, type JSX } from "solid-js";
import { compacting, compactingSince, liftVeil, veilLifted } from "../../state/conversationCompact";
import { cvt, cvtAround } from "../../state/conversationStrings";
import { formatClock, formatTokens } from "../../state/format";
import { TurnMark } from "../brand/TurnMark";
import { Button, Progress } from "../lib";
import * as L from "./look";

/**
 * The messages and the composer of conversation `conversation`, under its veil while it is
 * compacted. `tokens`: its context's size after the latest model call, when a call reported one.
 */
export function Veiled(props: { conversation: string; tokens: number | undefined; messages: JSX.Element; composer: JSX.Element }) {
  const held = () => compacting(props.conversation);
  const covered = () => held() && !veilLifted(props.conversation);
  let messages: HTMLDivElement | undefined;
  let composer: HTMLDivElement | undefined;
  // `inert` is written as the attribute it is: Solid sets `inert={…}` as a property, which a DOM
  // that does not know it (jsdom, an old webview) keeps as a plain field, holding nothing.
  createEffect(() => { messages?.toggleAttribute("inert", covered()); });
  createEffect(() => { composer?.toggleAttribute("inert", held()); });
  return (
    <div class={covered() ? L.VEILED_COVERED : L.VEILED} data-veiled={covered() ? "" : undefined}>
      <div ref={messages} class={L.VEILED_PART} data-veiled-part="messages">{props.messages}</div>
      <CompactingVeil conversation={props.conversation} tokens={props.tokens} />
      <div ref={composer} class={held() && !covered() ? L.VEILED_HELD : L.VEILED_PART} data-veiled-part="composer">{props.composer}</div>
    </div>
  );
}

/** The veil itself: empty between compactions, the veil while one runs, one line once lifted. */
export function CompactingVeil(props: { conversation: string; tokens: number | undefined }) {
  const since = () => compactingSince(props.conversation);
  const mode = (): keyof typeof L.VEIL => {
    if (since() === null) return "off";
    return veilLifted(props.conversation) ? "lifted" : "veil";
  };
  let region: HTMLDivElement | undefined;
  /** Lifts the veil or puts it back, and moves the focus to the button that undoes it (the pressed one is gone). */
  const lift = (to: boolean) => {
    liftVeil(props.conversation, to);
    queueMicrotask(() => { region?.querySelector<HTMLElement>("[data-action]")?.focus(); });
  };
  return (
    <div ref={region} class={L.VEIL[mode()]} role="status" aria-live="polite" data-compacting-veil={mode()}>
      <Show when={since() !== null}>
        <Running since={since() ?? 0} tokens={props.tokens} lifted={mode() === "lifted"} onLift={lift} />
      </Show>
    </div>
  );
}

/** The counting clock, in the place a sentence gives it: a timer, which is not announced as it counts. */
function Clock(props: { ms: number }) {
  return <span role="timer" aria-live="off" data-veil-elapsed>{formatClock(props.ms)}</span>;
}

/** What the veil says while the compaction runs, the time counting every second since `since`. */
function Running(props: { since: number; tokens: number | undefined; lifted: boolean; onLift: (to: boolean) => void }) {
  const [now, setNow] = createSignal(Date.now());
  const timer = setInterval(() => { setNow(Date.now()); }, 1000);
  onCleanup(() => { clearInterval(timer); });
  const clock = () => <Clock ms={now() - props.since} />;
  const detail = () =>
    props.tokens === undefined
      ? cvtAround("compact.detail", "elapsed")
      : cvtAround("compact.detailTokens", "elapsed", { tokens: formatTokens(props.tokens) });
  return (
    <Show
      when={props.lifted}
      fallback={
        <div class={L.VEIL_BOX}>
          <TurnMark state="wait" size={28} />
          <p class={L.VEIL_TITLE}>{cvt("compact.running")}</p>
          <p class={L.VEIL_DETAIL} data-veil-detail>{detail()[0]}{clock()}{detail()[1]}</p>
          {/* Decorative: nothing is measured, and the words above say it runs. */}
          <Progress class={L.VEIL_BAR} label={cvt("compact.running")} progress={null} aria-hidden="true" />
          <Button class={L.VEIL_LIFT} emphasis="low" icon="eye" data-action="lift-veil" onPress={() => { props.onLift(true); }}>
            {cvt("compact.lift")}
          </Button>
        </div>
      }
    >
      <TurnMark state="wait" size={14} />
      <p class={L.VEIL_LIFTED_TEXT}>{cvtAround("compact.lifted", "elapsed")[0]}{clock()}{cvtAround("compact.lifted", "elapsed")[1]}</p>
      <Button emphasis="low" icon="eye-off" data-action="cover-veil" onPress={() => { props.onLift(false); }}>
        {cvt("compact.cover")}
      </Button>
    </Show>
  );
}

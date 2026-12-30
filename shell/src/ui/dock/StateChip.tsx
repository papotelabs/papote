// A conversation's state chip, shared by the list's rows (ConversationRow.tsx), the open
// conversation's status line (StatusLine.tsx) and the palette's rows (PaletteRow.tsx).

import type { Conversation } from "@bindings/Conversation";
import { cvt } from "../../state/conversationStrings";
import { PLACE_LABEL, STATE_LABEL } from "../../state/format";
import * as L from "./look";

/** The mark of a prepared or proposed conversation whose task waits to be sent. */
export const UNSENT_MARK = "✎";

/**
 * A conversation's state: its mark and its words (`st-l`; a narrow place may keep the mark alone,
 * the words then read to a screen reader and shown in the tooltip; Ended keeps its words always).
 * `compacting`: a compaction of it runs (state/conversationCompact.ts), so the chip says
 * "Compacting…" in Working's look, its mark turning. `waiting`: a working conversation waits for a
 * free process place (state/format.ts's `waitsForPlace`), so it says "Waiting for a place" in
 * Working's look, its mark standing still. `unsent`: its task waits to be sent (suggestion.ts's
 * `taskUnsent`), so it says "Not sent" in Your turn's look. `data-state` keeps the conversation's
 * state either way.
 */
export function StateChip(props: { state: Conversation["state"]; compacting?: boolean; unsent?: boolean; waiting?: boolean }) {
  const look = (): Conversation["state"] => (props.compacting ? "working" : props.state);
  const waits = () => props.waiting === true && props.state === "working" && !props.compacting;
  const unsent = () => props.unsent === true && props.compacting !== true && !waits();
  const text = () => {
    if (props.compacting) return cvt("compact.chip");
    if (waits()) return PLACE_LABEL.text;
    return unsent() ? cvt("state.unsent") : STATE_LABEL[props.state].text;
  };
  const mark = () => {
    if (waits()) return PLACE_LABEL.mark;
    return unsent() ? UNSENT_MARK : STATE_LABEL[look()].mark;
  };
  return (
    <span
      class={L.ST[look()]}
      data-state={props.state}
      data-compacting={props.compacting ? "" : undefined}
      data-waiting={waits() ? "place" : undefined}
      data-unsent={unsent() ? "" : undefined}
      title={unsent() ? cvt("state.unsentHint") : text()}
    >
      <span class={waits() ? "" : L.ST_MARK[look()]} aria-hidden="true">{mark()}</span>
      <span class={look() === "ended" ? undefined : "st-l"}> {text()}</span>
    </span>
  );
}

// Why a plugin added here failed, said whole on its own line of its store page's header. The reason
// can be a long sentence that says what to do (a grant given to another copy: remove it and add it
// again), which the "failed in" badge's tooltip alone would hide from a keyboard or a touch screen.

import { Show } from "solid-js";
import { MP_FAILED } from "./storeLook";

/** Ends a sentence already: a full stop, a question or exclamation mark, an ellipsis, maybe in quotes or brackets. */
const ENDED = /[.!?…。！？]["'’”»)\]]*$/u;

/** The reason as a sentence: its first letter capitalised, a full stop added when it has no end mark. */
export function asSentence(text: string): string {
  const t = text.trim();
  if (t === "") return t;
  const first = t.codePointAt(0) ?? 0;
  const head = String.fromCodePoint(first);
  const body = head.toUpperCase() + t.slice(head.length);
  return ENDED.test(body) ? body : `${body}.`;
}

export function FailedReason(props: { error: string | null | undefined }) {
  return (
    <Show when={props.error?.trim()}>
      {(why) => <p class={MP_FAILED} data-part="failed-reason">{asSentence(why())}</p>}
    </Show>
  );
}

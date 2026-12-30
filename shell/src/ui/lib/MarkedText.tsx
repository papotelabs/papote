// A row label with parts highlighted (`ui-list-item`'s `marks`, marks.ts): each marked part a
// <mark>, the rest plain text, so the text and its accessible name stay the label's. Without marks
// it is the bare text, the DOM a row drew before marks existed.

import { For, Show, createMemo } from "solid-js";
import { partsOf, type TextMark } from "./marks";

/**
 * The editor's find-match look (editor/theme.ts `.cm-find-match`): the pending tones, which base.css
 * and theme.css set for light and dark, with a ring so the match shows without its colour, and an
 * outline where forced colours drop both. Its own background and text keep it readable on a
 * hovered, selected or toned row; a dim row fades it with the rest.
 */
export const MATCH_MARK =
  "rounded-[2px] bg-pending-bg text-pending-text shadow-[0_0_0_1px_var(--pending-border)] forced-colors:outline-1";

export function MarkedText(props: { text: string; marks: readonly TextMark[] | undefined }) {
  const parts = createMemo(() => (props.marks === undefined || props.marks.length === 0 ? null : partsOf(props.text, props.marks)));
  return (
    <Show when={parts()} fallback={props.text}>
      {(list) => (
        <For each={list()}>
          {(part) => (part.marked ? <mark class={MATCH_MARK} data-mark="">{part.text}</mark> : part.text)}
        </For>
      )}
    </Show>
  );
}

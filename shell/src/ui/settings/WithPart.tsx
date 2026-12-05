// A translated sentence with an element drawn in it (a badge, a fingerprint), where its `{key}`
// placeholder is: sx leaves an unfilled placeholder as it is, so the words keep their order in
// any language. Shared by Edit… and Add a source.

import { Show, type JSX } from "solid-js";

/** `text` with the element `part` drawn where its `{key}` is. */
export function WithPart(props: { text: string; key: string; part: JSX.Element }) {
  const pieces = () => props.text.split(`{${props.key}}`);
  return (
    <>
      {pieces()[0]}
      <Show when={pieces().length > 1}>
        {props.part}
        {pieces().slice(1).join("")}
      </Show>
    </>
  );
}

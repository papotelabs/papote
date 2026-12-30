// A count of the header search that is only a lower bound (the conversations' search stopped at
// its reading limit: `partial`): drawn "252+", said "252 or more", in the words around it.

import type { JSX } from "solid-js";
import { ps } from "../../state/paletteStrings";

/** `count` between the two parts of a text cut around it (paletteStrings.ts's `psAround`), as "252+". */
export function AtLeast(props: { count: number; around: readonly [string, string] }): JSX.Element {
  return (
    <>
      {props.around[0]}
      {String(props.count)}
      <span aria-hidden="true">{ps("atLeast.mark")}</span>
      <span class="sr-only">{ps("atLeast.said")}</span>
      {props.around[1]}
    </>
  );
}

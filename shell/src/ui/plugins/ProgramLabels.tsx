// The labels beside a program a plugin asks to run: that it runs commands as the person, with the
// large-permission warning when the core classed it (state/sandboxLines.ts). Drawn by the add card
// (GrantList.tsx) and by the store page (settings/StoreSections.tsx).

import type { ProgramFlag } from "@bindings/ProgramFlag";
import { Show } from "solid-js";
import { LARGE_WORDS, RUNS_AS_YOU } from "../../state/sandboxLines";
import { PLABEL, PLABEL_BIG, PLABELS } from "./grantLook";

/** Nothing for a program the core did not flag. */
export function ProgramLabels(props: { flag: ProgramFlag | null }) {
  return (
    <Show when={props.flag}>
      {(f) => (
        <span class={PLABELS} data-program={f().name}>
          <span class={PLABEL}>{RUNS_AS_YOU}</span>
          <Show when={f().large}>
            {(large) => <span class={PLABEL_BIG} data-large={large()}>{LARGE_WORDS[large()]}</span>}
          </Show>
        </span>
      )}
    </Show>
  );
}

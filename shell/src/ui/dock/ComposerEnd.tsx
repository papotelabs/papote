// End beside Send for a conversation whose working folder's plugin declares end actions (Git's
// worktree: merge, push, pull request, discard, keep): as in the ⋯ menu, those replace a plain End,
// so the button opens a menu of them, each opening the end dialog (state/conversationEnd.ts) or,
// for one that ends at once, ending it (state/endNow.ts; the button says it is working meanwhile),
// and the folder is never left behind unsaid. A conversation with none keeps Composer.tsx's plain End.

import type { EndAction } from "@bindings/EndAction";
import { For, createEffect, createMemo, createSignal } from "solid-js";
import { chooseEnd, drawnAsSafe, endingNow, endsAtOnce } from "../../state/endNow";
import { et } from "../../state/endStrings";
import { probeEndSafety, shownEnd } from "../../state/endSafety";
import { Button } from "../lib";
import { Menu, MenuItem } from "../lib/Menu";
import { STATE_ITEM, endItem } from "./dockMenus";

/** The button's tooltip: what it offers. */
const END_TITLE = "End this conversation: choose what becomes of its working folder";

export function ComposerEnd(props: { conversation: string; actions: readonly EndAction[]; disabled: boolean; title?: string }) {
  const [open, setOpen] = createSignal(false);
  const [button, setButton] = createSignal<HTMLButtonElement>();
  // As the ⋯ menu does once open: an action with a safe title asks whether it loses work.
  createEffect(() => { if (open()) probeEndSafety(props.conversation, props.actions); });
  return (
    <>
      <Button
        ref={setButton}
        emphasis="low"
        icon={STATE_ITEM.ended.icon}
        disabled={props.disabled || endingNow(props.conversation)}
        aria-busy={endingNow(props.conversation) ? "true" : undefined}
        title={props.title ?? END_TITLE}
        data-action="end-choices"
        onPress={() => { setOpen(!open()); }}
      >
        {endingNow(props.conversation) ? et("working") : "End"}
      </Button>
      <Menu open={open()} anchor={button()} label={STATE_ITEM.ended.label} onClose={() => { setOpen(false); }}>
        <For each={props.actions}>
          {(declared) => {
            // A memo: the click reads the title as drawn, not as the clock would give it then.
            const action = createMemo(() => shownEnd(props.conversation, declared));
            return (
              <MenuItem
                icon={endItem(action()).icon}
                label={endItem(action()).label}
                danger={endItem(action()).danger}
                data-action={`end-${declared.id}`}
                aria-haspopup={endsAtOnce(declared) ? undefined : "dialog"}
                // The dialog gets the declared action and shows it by its own plan.
                onSelect={() => { chooseEnd({ conversation: props.conversation, action: declared, card: null }, drawnAsSafe(declared, action())); }}
              />
            );
          }}
        </For>
      </Menu>
    </>
  );
}

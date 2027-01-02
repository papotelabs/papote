// The top bar's Back and Forward (wiki: App shell and workspace, "Back and Forward"): after the
// logo's box, before the line and the workspace switcher; each 32px square in the 48px bar from
// regular width (the mockups' `.hb`); each disabled with nowhere to go in this
// window's history; in a window under 44rem wide they start the bar's second row, with their 44px
// targets (topbarLook.ts's BAR). Their keys are the keymap's
// `papote.history.back` and `papote.history.forward` (state/shellCommands.ts), rebindable, and
// each title says the key as it is bound now.

import type { KeyCommandDef } from "../../keys/keymap";
import { keysOf } from "../../keys/keymap";
import { keyLabel, onMac } from "../../plugins/keys";
import { overrides } from "../../state/keymap";
import { canBack, canForward, goBack, goForward } from "../../state/router";
import { BACK_COMMAND, FORWARD_COMMAND } from "../../state/shellCommands";
import { IconButton } from "../lib";
import { cx } from "../lib/native";
import { HISTORY_NAV } from "./topbarLook";

/** Each button's box from regular width, a 32px square (the library's 44px target below it). */
const NAV_BOX = "regular:inline-[2rem] regular:block-[2rem]";

/**
 * Muted, the text colour on hover; a 1.15rem chevron (`svg.` outranks the button's own icon
 * size), mirrored right to left, where Back points right.
 */
const NAV_BUTTON = cx(NAV_BOX, "text-muted enabled:hover:text-text disabled:hover:bg-transparent [&_svg.ui-icon]:inline-[1.15rem] [&_svg.ui-icon]:block-[1.15rem] rtl:[&_svg.ui-icon]:-scale-x-100");

/** "Back (Alt ←)": the command's title and its first key now, when it has one. */
function titleOf(def: KeyCommandDef): string {
  const key = keysOf(def, overrides())[0];
  return key === undefined ? def.title : `${def.title} (${keyLabel(key, onMac())})`;
}

export function HistoryNav() {
  return (
    <fieldset aria-label="History" class={cx("inline-flex flex-none items-center gap-[0.125rem] m-0 min-inline-0 border-0 p-0", HISTORY_NAV)} data-part="history-nav">
      <IconButton
        icon="chevron-left"
        label={BACK_COMMAND.title}
        title={titleOf(BACK_COMMAND)}
        class={NAV_BUTTON}
        disabled={!canBack()}
        data-action="history-back"
        onPress={goBack}
      />
      <IconButton
        icon="chevron-right"
        label={FORWARD_COMMAND.title}
        title={titleOf(FORWARD_COMMAND)}
        class={NAV_BUTTON}
        disabled={!canForward()}
        data-action="history-forward"
        onPress={goForward}
      />
    </fieldset>
  );
}

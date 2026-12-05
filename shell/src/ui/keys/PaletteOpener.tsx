// The top bar's way into the Ctrl K palette (mockup: generic/app-shell-workspace.html): the search
// icon, the bell's and the gear's size; its name and its key in the tooltip.

import { keyLabel, onMac } from "../../plugins/keys";
import { openPalette, paletteOpen } from "../../state/palette";
import { IconButton } from "../lib";
import { TB_ICON } from "../frame/topbarLook";

const LABEL = "Search or run a command";
/** Muted as the bell is; its glyph the bell's size. */
const OPENER = `text-muted hover:text-text aria-expanded:text-text [&_.ui-icon]:inline-[1.1rem] [&_.ui-icon]:block-[1.1rem] ${TB_ICON}`;

export function PaletteOpener() {
  const key = keyLabel("Mod+K", onMac());
  return (
    <IconButton
      class={OPENER}
      icon="search"
      data-action="open-palette"
      label={LABEL}
      title={`${LABEL} (${key})`}
      aria-haspopup="dialog"
      aria-expanded={paletteOpen()}
      onPress={() => { openPalette(); }}
    />
  );
}

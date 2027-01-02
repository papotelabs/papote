// The top bar's way into the header search: the search icon alone at every width, drawn as its
// neighbours the robot and the bell are (BELL_BUTTON: the bar's 1.75rem box from regular width,
// 44px below it, no border nor fill at rest). Its name is "Search or run a command", its tooltip
// adds the key ("Search or run a command (Ctrl K)").

import { keyLabel, onMac } from "../../plugins/keys";
import { openPalette, paletteOpen } from "../../state/palette";
import { ps } from "../../state/paletteStrings";
import { IconButton } from "../lib";
import { BELL_BUTTON } from "../frame/bellLook";

export function PaletteOpener() {
  const key = keyLabel("Mod+K", onMac());
  return (
    <IconButton
      class={BELL_BUTTON}
      icon="search"
      data-action="open-palette"
      label={ps("label")}
      title={ps("opener.title", { key })}
      aria-haspopup="dialog"
      aria-expanded={paletteOpen()}
      onPress={() => { openPalette(); }}
    />
  );
}

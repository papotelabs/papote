// The top bar's way into the header search (mockup search/redo 1, its note): a field-shaped button,
// "Search" and its key, from regular width; the search icon alone, as the bell and the gear, below.
// Its name and tooltip stay "Search or run a command (Ctrl K)".

import { keyLabel, onMac } from "../../plugins/keys";
import { openPalette, paletteOpen } from "../../state/palette";
import { ps } from "../../state/paletteStrings";
import { Button } from "../lib";
import { cx } from "../lib/native";
import { KBD, OPENER, OPENER_KEY, OPENER_TEXT } from "./paletteLook";

export function PaletteOpener() {
  const key = keyLabel("Mod+K", onMac());
  return (
    <Button
      class={OPENER}
      icon="search"
      data-action="open-palette"
      label={ps("label")}
      title={ps("opener.title", { key })}
      aria-haspopup="dialog"
      aria-expanded={paletteOpen()}
      onPress={() => { openPalette(); }}
    >
      <span class={OPENER_TEXT} aria-hidden="true">{ps("opener.text")}</span>
      <kbd class={cx(KBD, OPENER_KEY)} aria-hidden="true">{key}</kbd>
    </Button>
  );
}

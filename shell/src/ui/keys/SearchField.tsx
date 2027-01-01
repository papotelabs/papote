// The top bar's search field, centred on the window from regular width (Topbar.tsx; under it the
// search icon alone, PaletteOpener.tsx): drawn as a field, it is a button that opens the palette
// (the header search), its placeholder words "Search or run a command" and the palette's key as it
// is bound now (`Ctrl K`, `⌘ K` on macOS). Its name is the words it shows, both of them (a name
// apart from the visible words fails WCAG's label-in-name); its tooltip says the same.

import { Show } from "solid-js";
import { keysOf } from "../../keys/keymap";
import { keyLabel, onMac } from "../../plugins/keys";
import { overrides } from "../../state/keymap";
import { openPalette, paletteOpen } from "../../state/palette";
import { ps } from "../../state/paletteStrings";
import { PALETTE_COMMAND } from "../../state/shellCommands";
import { Button } from "../lib";
import { cx } from "../lib/native";

/**
 * The field: 32px high on the page's ground, the strong border; as wide as its column (topbarLook.ts's
 * BAR_MIDDLE: 15rem, 18.75rem from wide and 27.5rem from 110rem, the mockups' 300px and 440px,
 * narrower when the breadcrumb needs the room); the accent's line on hover and while open. Drawn on
 * the library's low button, whose own fill, border, padding, size and weight it replaces (`!`, for
 * the two lists meet on the same properties); its icon by a selector that outranks the button's.
 * Narrow, its key, then its words, are kept for assistive software alone (its name stays what it
 * says), down to its icon, centred.
 */
const FIELD = cx(
  "block-[2rem] inline-full min-inline-0",
  "gap-2! border-border-strong! bg-bg! ps-[11px]! pe-[6px]! text-sm! font-normal! text-muted",
  "hover:border-accent-line! hover:bg-bg! hover:text-text aria-expanded:border-accent-line!",
  "[&_svg.ui-icon]:inline-[0.875rem] [&_svg.ui-icon]:block-[0.875rem]",
  "@max-[5rem]/search:justify-center @max-[5rem]/search:gap-0! @max-[5rem]/search:px-0!",
);
const WORDS = "min-inline-0 flex-1 truncate text-start @max-[5rem]/search:sr-only";
/** The key, as a keycap at the field's end. */
const KBD = "ms-auto flex-none rounded-[4px] border border-border bg-surface px-[5px] py-[3px] font-sans text-[10.5px] leading-none font-semibold text-muted @max-[9rem]/search:sr-only";

export function SearchField() {
  const key = () => {
    const bound = keysOf(PALETTE_COMMAND, overrides())[0];
    return bound === undefined ? null : keyLabel(bound, onMac());
  };
  const name = () => {
    const k = key();
    return k === null ? ps("label") : ps("opener.title", { key: k });
  };
  return (
    <Button
      emphasis="low"
      icon="search"
      class={FIELD}
      data-action="open-palette"
      data-part="bar-search"
      title={name()}
      aria-haspopup="dialog"
      aria-expanded={paletteOpen()}
      onPress={() => { openPalette(); }}
    >
      <span class={WORDS}>{ps("label")}</span>
      <Show when={key()}>{(k) => <kbd class={KBD}>{k()}</kbd>}</Show>
    </Button>
  );
}

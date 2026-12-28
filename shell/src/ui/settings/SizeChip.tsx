// A size, as a chip (wiki: Permissions and approval levels › 2): small, medium or large, in the
// colours the rest of the shell gives quiet, pending and bad things. Drawn on every item row.

import type { Size } from "@bindings/Size";
import { capitalised } from "../../state/agentEntries";
import { SIZES } from "../../state/riskSizes";
import { lv } from "./levelStrings";
import { SIZE_CHIP } from "./levelsLook";

/** A size in words, as the chips and the size controls say it. */
export function sizeWord(size: Size): string {
  return lv(`size.${size}`);
}

/** The sizes as Risk sizes' buttons write them: capitalised, like the buttons beside them (the chip keeps lower case). */
export const SIZE_CHOICES = SIZES.map((s) => ({ value: s, label: capitalised(sizeWord(s)) }));

export function SizeChip(props: { size: Size }) {
  return (
    <span class={SIZE_CHIP[props.size]} data-size={props.size} title={lv("size.title", { size: sizeWord(props.size) })}>
      {sizeWord(props.size)}
    </span>
  );
}

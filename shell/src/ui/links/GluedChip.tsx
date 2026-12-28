// A link chip drawn with the punctuation written against it (state/chipGlue.ts), in one run a line
// does not break. Shared by the texts that draw chips (LinkedText.tsx, ui/lib/MarkdownTree.tsx).

import type { JSX } from "solid-js";
import type { Glued } from "../../state/chipGlue";
import { CHIP_GLUED } from "./chipLook";

/** `children` draws the chip; `--chip-glue` is the room the punctuation takes, which the chip leaves free (chipLook.ts's CHIP_BOX). */
export function GluedChip<C>(props: { glued: Glued<C>; children: (chip: C) => JSX.Element }) {
  return (
    <span class={CHIP_GLUED} data-chip-glued="" style={{ "--chip-glue": `${String(props.glued.before.length + props.glued.after.length)}ch` }}>
      {props.glued.before}
      {props.children(props.glued.chip)}
      {props.glued.after}
    </span>
  );
}

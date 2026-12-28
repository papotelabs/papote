// The header search's kinds (mockups search/redo 1 to 4): All, then each kind with its count, "…"
// while it is still searched, dimmed when it has nothing to go to. Toggle chips in a labelled
// group, each named with its count; the field keeps the focus (Tab and Shift+Tab there move
// between them), so a press on one gives it back.

import { For, Show } from "solid-js";
import { allCount, chipCount, type ChipCount } from "../../keys/kindResults";
import { narrowPalette, paletteFound, paletteKinds, paletteNarrowed, paletteQuery } from "../../state/palette";
import { ps } from "../../state/paletteStrings";
import { Chip } from "../lib";
import { KINDS, KIND_COUNT, KIND_EMPTY } from "./paletteLook";

function countText(c: ChipCount): string | null {
  if (c.count !== null) return ps(c.waiting ? "chip.nMore" : "chip.n", { count: c.count });
  return c.waiting ? ps("chip.dots") : null;
}

function KindChip(props: { id: string | null; label: string; count: ChipCount; onPicked: () => void }) {
  const on = () => paletteNarrowed() === props.id;
  const name = () => {
    const kind = props.label;
    if (props.count.count !== null) return ps("chip.count", { kind, count: props.count.count });
    if (props.count.waiting) return ps("chip.waiting", { kind });
    return props.count.empty ? ps("chip.none", { kind }) : kind;
  };
  return (
    <Chip
      label={props.label}
      selected={on()}
      aria-label={name()}
      tabindex={-1}
      data-kind={props.id ?? "all"}
      class={props.count.empty && !on() ? KIND_EMPTY : undefined}
      onPress={() => {
        narrowPalette(props.id);
        props.onPicked();
      }}
    >
      <Show when={countText(props.count)}>{(t) => <span class={KIND_COUNT} aria-hidden="true">{t()}</span>}</Show>
    </Chip>
  );
}

export function PaletteKinds(props: { onPicked: () => void }) {
  return (
    <div role="group" aria-label={ps("kinds")} class={KINDS} data-part="kinds">
      <KindChip id={null} label={ps("kind.all")} count={allCount(paletteKinds(), paletteFound(), paletteQuery())} onPicked={props.onPicked} />
      <For each={paletteKinds()}>
        {(k) => <KindChip id={k.id} label={k.label} count={chipCount(paletteFound().get(k.id), paletteQuery())} onPicked={props.onPicked} />}
      </For>
    </div>
  );
}

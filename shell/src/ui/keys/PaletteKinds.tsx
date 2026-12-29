// The header search's kinds (mockups search/redo 1 to 4): All, then each kind with its count, "…"
// while it is still searched, dimmed with no count when it has nothing to go to; narrowed to a
// kind, All shows no count (it would be that kind's alone). Toggle chips in a labelled group, each
// named by its own words, what it shows then what that means ("Files 6 found", the meaning for
// screen readers alone), so the name holds the visible words in order; the field keeps the focus
// (Tab and Shift+Tab there move between them), so a press on one gives it back.

import { For, Show } from "solid-js";
import { allCount, chipCount, type ChipCount } from "../../keys/kindResults";
import { narrowPalette, paletteFound, paletteKinds, paletteNarrowed, paletteQuery } from "../../state/palette";
import { ps, psAround } from "../../state/paletteStrings";
import { Chip } from "../lib";
import { AtLeast } from "./PaletteCount";
import { KINDS, KIND_COUNT, KIND_EMPTY } from "./paletteLook";

const NO_COUNT: ChipCount = { count: null, atLeast: false, waiting: false, empty: false, missing: null };

/** What the chip shows after its name: the count, "…" while it is still searched. */
export function countText(c: ChipCount): string | null {
  if (c.count !== null) return ps(c.waiting ? "chip.nMore" : "chip.n", { count: c.count });
  return c.waiting ? ps("chip.dots") : null;
}

/** What the chip's count means, said to screen readers after it; null when it shows nothing. */
export function chipMeaning(c: ChipCount): string | null {
  if (c.count !== null) return ps(c.waiting ? "chip.foundMore" : "chip.found");
  if (c.waiting) return ps("chip.waiting");
  if (c.missing !== null) return ps(c.missing === "timeout" ? "chip.timeout" : "chip.failed");
  return c.empty ? ps("chip.none") : null;
}

function KindChip(props: { id: string | null; label: string; count: ChipCount; onPicked: () => void }) {
  const on = () => paletteNarrowed() === props.id;
  /** A count that is only a lower bound, the search done: "252+", said "252 or more". */
  const atLeast = () => (props.count.atLeast && !props.count.waiting ? props.count.count : null);
  return (
    <Chip
      label={props.label}
      selected={on()}
      tabindex={-1}
      data-kind={props.id ?? "all"}
      data-empty={props.count.empty ? "" : undefined}
      class={props.count.empty && !on() ? KIND_EMPTY : undefined}
      onPress={() => {
        narrowPalette(props.id);
        props.onPicked();
      }}
    >
      <Show when={countText(props.count)}>
        {(t) => (
          <span class={KIND_COUNT} data-part="count">
            <Show when={atLeast()} fallback={t()}>{(n) => <AtLeast count={n()} around={psAround("chip.n", "count")} />}</Show>
          </span>
        )}
      </Show>
      <Show when={chipMeaning(props.count)}>{(m) => <span class="sr-only">{` ${m()}`}</span>}</Show>
    </Chip>
  );
}

export function PaletteKinds(props: { onPicked: () => void }) {
  const all = () => (paletteNarrowed() === null ? allCount(paletteKinds(), paletteFound(), paletteQuery()) : NO_COUNT);
  return (
    <div role="group" aria-label={ps("kinds")} class={KINDS} data-part="kinds">
      <KindChip id={null} label={ps("kind.all")} count={all()} onPicked={props.onPicked} />
      <For each={paletteKinds()}>
        {(k) => <KindChip id={k.id} label={k.label} count={chipCount(paletteFound().get(k.id), paletteQuery())} onPicked={props.onPicked} />}
      </For>
    </div>
  );
}

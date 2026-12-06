// The dev build's marker (mockup dev-build-marker, marker 1 "Pill"): a small yellow "DEV" after
// the logo in the top bar. Nothing in a release build.

import { Show } from "solid-js";
import { flavour } from "../../state/flavour";

const TITLE = "Development build, run from source";
const PILL =
  "inline-flex flex-none cursor-default items-center whitespace-nowrap rounded-pill border border-[var(--dev-ink)] bg-[var(--dev)] px-2 py-[0.05rem] text-[0.66rem]/[1.4] font-extrabold tracking-[0.06em] text-[var(--dev-ink)] uppercase";

export function DevPill() {
  return (
    <Show when={flavour() === "dev"}>
      <span class={PILL} role="img" aria-label={TITLE} title={TITLE} data-part="dev-pill">DEV</span>
    </Show>
  );
}

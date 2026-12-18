// What the inline end form under a finish card leaves once its end returned a link (mockup
// git-worktrees 14, "Finish card, pull request opened"): the plugin's outcome and the link to what
// it made, so the pull request stays one click away after the conversation ended. Kept by
// state/conversationEnd.ts (`settleEnd`) until a new end opens under the same card.

import { For, Show } from "solid-js";
import type { EndSettled } from "../../state/conversationEnd";
import { et } from "../../state/endStrings";
import { Glyph, Link } from "../lib";
import { CONFIRM_WARNINGS } from "../cards/look";
import { cx } from "../lib/native";

const SETTLED = cx(
  "flex flex-col gap-1 rounded-md border border-ok-border bg-ok-bg px-3 py-2 text-sm text-ok-text",
  "[&_.ui-link]:font-semibold [&_.ui-link]:text-current [&_.ui-link]:[overflow-wrap:anywhere]",
);

export function EndSettledView(props: { settled: EndSettled }) {
  return (
    <section class={SETTLED} aria-label={et("settled.label", { action: props.settled.action.title })} data-end-settled="" data-action={props.settled.action.id}>
      <p class="m-0 flex items-start gap-2" role="status">
        <Glyph name={props.settled.action.icon ?? "check"} />
        <span class="flex flex-col gap-[0.15rem]">
          <Show when={props.settled.outcome !== ""}>
            <span data-end-outcome="">{props.settled.outcome}</span>
          </Show>
          <Link href={props.settled.link.url} data-end-link="">{props.settled.link.title}</Link>
        </span>
      </p>
      <Show when={props.settled.warnings.length > 0}>
        <ul class={CONFIRM_WARNINGS} aria-label={et("warnings")} data-end-warnings="">
          <For each={props.settled.warnings}>{(w) => <li><Glyph name="triangle-alert" /><span>{w}</span></li>}</For>
        </ul>
      </Show>
    </section>
  );
}

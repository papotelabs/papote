// The "Compacted here" divider (wiki: Agent protocol › What the person sees), drawn after the last
// message a compaction covers. Every message stays shown; the model reads the summary instead of
// those above. A Papote summary opens below the line; the provider's own compaction has none.

import type { Compaction } from "@bindings/Compaction";
import { Show } from "solid-js";

/** "Compacted here · claude-code/default · ~182k tokens before · $0.09". */
export function compactionLine(c: Compaction): string {
  const parts = ["Compacted here", c.by === "provider" ? `by ${c.model.split("/")[0] ?? c.model}` : c.model];
  if (c.tokensBefore !== null) parts.push(`~${Math.round(c.tokensBefore / 1000)}k tokens before`);
  if (c.costMicros > 0) parts.push(`$${(c.costMicros / 1_000_000).toFixed(2)}`);
  return parts.join(" · ");
}

export function CompactedHere(props: { compaction: Compaction }) {
  return (
    <div class="my-2 flex flex-col gap-1 text-xs text-muted" data-compacted-here>
      {/* The separator is the dashed line alone: a separator's children are presentational, which
          would hide the summary's disclosure from assistive technology. */}
      <hr class="m-0 border-0 border-t border-dashed border-current" />
      <Show
        when={props.compaction.summary}
        fallback={<span>{compactionLine(props.compaction)}</span>}
      >
        {(summary) => (
          <details>
            <summary class="cursor-pointer">{compactionLine(props.compaction)}</summary>
            <p class="mt-1 whitespace-pre-wrap">{summary()}</p>
          </details>
        )}
      </Show>
    </div>
  );
}

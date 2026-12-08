// `ui-blame`: a file's text, one line per row, with a column before it that names, on the first
// line of each run of lines one commit last changed, the short hash, the author and when. The column
// stays in place while the text scrolls sideways; pressing it selects the commit. Plain text: no
// syntax colours (the editor's gutter markers are the other face of blame).

import { For, Show, createMemo, splitProps } from "solid-js";
import type { BlameRow } from "@papote/plugin";
import { classes, cx, type Native } from "../native";
import { Time } from "../meters/Meters";
import { BLAME } from "./gitLook";
import { blameLines, shortHash } from "./gitModel";
import { GIT_WORDS } from "./gitStrings";

export interface BlameProps extends Native<HTMLElement> {
  label: string;
  text: string;
  rows: readonly BlameRow[];
  selected?: string;
  onSelect?: (hash: string, line: number) => void;
}

/** The tooltip of a run: hash, summary, author. */
function titleOf(row: BlameRow): string {
  if (row.hash === "") return GIT_WORDS.uncommitted;
  return [shortHash(row.hash), row.summary, row.author].filter((s): s is string => s !== undefined && s !== "").join(" · ");
}

export function Blame(props: BlameProps) {
  const [own, rest] = splitProps(props, ["label", "text", "rows", "selected", "onSelect", "class"]);
  const model = createMemo(() => blameLines(own.text, own.rows));
  return (
    <section {...rest} class={classes(BLAME.region, own.class)} aria-label={own.label}>
      <For each={model().lines}>
        {(line) => (
          <div class={cx(BLAME.line, line.first && BLAME.runStart, line.row && line.row.hash !== "" && line.row.hash === own.selected && BLAME.selected)} data-line={line.number}>
            <span class={BLAME.gutter}>
              <Show when={line.first ? line.row : null}>
                {(row) => (
                  <button type="button" class={BLAME.gutterButton} title={titleOf(row())} disabled={row().hash === ""} onClick={() => { own.onSelect?.(row().hash, line.number); }}>
                    <span class={BLAME.hash}>{row().hash === "" ? GIT_WORDS.uncommitted : shortHash(row().hash)}</span>
                    <span class={BLAME.author}>{row().author}</span>
                    <Show when={row().at !== undefined}>
                      <span class={BLAME.time}><Time spec={{ at: row().at ?? 0, mode: "relative", until: null, done: "", precision: "minute" }} /></span>
                    </Show>
                  </button>
                )}
              </Show>
            </span>
            <span class={BLAME.number} aria-hidden="true">{line.number}</span>
            <span class={BLAME.code}>{line.text === "" ? "​" : line.text}</span>
          </div>
        )}
      </For>
      <Show when={model().cut > 0}><p class={BLAME.cut}>{GIT_WORDS.blameCut(model().cut)}</p></Show>
    </section>
  );
}

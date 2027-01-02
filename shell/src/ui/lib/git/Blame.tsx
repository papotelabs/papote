// `ui-blame`: a file's text, one line per row, with a column before it that names, on the first
// line of each run of lines one commit last changed, the short hash, the author and when. The column
// and the line numbers stay in place while the text scrolls sideways; pressing the column selects
// the commit. Plain text: no syntax colours (the editor's gutter markers are the other face of
// blame). Framed and set as `ui-diff` is (gitLook.ts); a tab stop while it overflows, so the
// keyboard can scroll it.

import { For, Show, createEffect, createMemo, createSignal, on, onCleanup, onMount, splitProps } from "solid-js";
import type { BlameRow } from "@papote/plugin";
import { classes, cx, type Native } from "../native";
import { scrollFocus } from "../scrollFocus";
import { useKeptScroll } from "../keptScroll";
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
  /** The owner's name for this blame (useKept.ts): its scroll place is kept under it. */
  keep?: string;
}

/** The tooltip of a run: hash, summary, author. */
function titleOf(row: BlameRow): string {
  if (row.hash === "") return GIT_WORDS.uncommitted;
  return [shortHash(row.hash), row.summary, row.author].filter((s): s is string => s !== undefined && s !== "").join(" · ");
}

/** The numbers' width: as many digits as the last line's, two at least, and their padding (8px). */
export function numberWidth(lines: number): string {
  return `calc(${String(Math.max(2, String(lines).length))}ch + 8px)`;
}

/** Whether `box` scrolls either way: its content wider or taller than it. */
export function overflows(box: Pick<HTMLElement, "scrollWidth" | "clientWidth" | "scrollHeight" | "clientHeight">): boolean {
  return box.scrollWidth > box.clientWidth + 1 || box.scrollHeight > box.clientHeight + 1;
}

/** The column of a run's first line: its commit, a button that selects it (none when not committed). */
function RunInfo(props: { row: BlameRow; line: number; onSelect?: (hash: string, line: number) => void }) {
  return (
    <button type="button" class={BLAME.gutterButton} title={titleOf(props.row)} disabled={props.row.hash === ""} onClick={() => { props.onSelect?.(props.row.hash, props.line); }}>
      <Show when={props.row.hash !== ""} fallback={<span class={BLAME.author}>{GIT_WORDS.uncommitted}</span>}>
        <span class={BLAME.hash}>{shortHash(props.row.hash)}</span>
        <span class={BLAME.author}>{props.row.author}</span>
        <Show when={props.row.at !== undefined}>
          <span class={BLAME.time}><Time spec={{ at: props.row.at ?? 0, mode: "relative", until: null, done: "", precision: "minute" }} /></span>
        </Show>
      </Show>
    </button>
  );
}

export function Blame(props: BlameProps) {
  const [own, rest] = splitProps(props, ["label", "text", "rows", "selected", "onSelect", "keep", "class", "ref"]);
  const keptRef = useKeptScroll(() => own.keep);
  const model = createMemo(() => blameLines(own.text, own.rows));
  const width = createMemo(() => numberWidth(model().lines.length));
  // A tab stop only while there is something to scroll, as a table that overflows is (display.tsx).
  const [scrolls, setScrolls] = createSignal(false);
  let box: HTMLElement | undefined;
  const measure = () => { if (box) setScrolls(overflows(box)); };
  onMount(() => {
    if (!box || typeof ResizeObserver === "undefined") return;
    const watch = new ResizeObserver(measure);
    watch.observe(box);
    onCleanup(() => { watch.disconnect(); });
  });
  // New text: its width and height are known once drawn.
  createEffect(on(model, () => { queueMicrotask(measure); }));
  return (
    <section
      {...rest}
      ref={(el) => { box = el; keptRef(el); if (typeof own.ref === "function") own.ref(el); }}
      class={classes(BLAME.region, own.class)}
      aria-label={own.label}
      {...scrollFocus(scrolls())}
    >
      <For each={model().lines}>
        {(line) => (
          <div class={cx(BLAME.line, line.first && BLAME.runStart, line.row && line.row.hash !== "" && line.row.hash === own.selected && BLAME.selected)} data-line={line.number}>
            <span class={BLAME.gutter}>
              <Show when={line.first ? line.row : null} fallback={<span class={BLAME.info} />}>
                {(row) => <RunInfo row={row()} line={line.number} onSelect={own.onSelect} />}
              </Show>
              <span class={BLAME.number} style={{ "inline-size": width() }} aria-hidden="true">{line.number}</span>
            </span>
            <span class={BLAME.code}>{line.text === "" ? "\u200B" : line.text}</span>
          </div>
        )}
      </For>
      <Show when={model().cut > 0}><p class={BLAME.cut}>{GIT_WORDS.blameCut(model().cut)}</p></Show>
    </section>
  );
}

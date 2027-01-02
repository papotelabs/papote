// `ui-commit-list`: commits newest first, each a row of short hash, subject, refs, author and
// time, with an optional graph column (lanes drawn in SVG from the commits' parents). One option is
// selected (`aria-selected`); a press selects it (`via` click), the arrow keys move it, Home and
// End go to the ends (`via` key), Enter or a double-click activates. A row's name is its visible
// text, a space between each part (the flex row shows none of them), so the refs and the time a
// sighted person reads are in it too (WCAG 2.5.3, axe's label-content-name-mismatch).

import { For, Show, createEffect, createMemo, createSignal, on, splitProps } from "solid-js";
import type { CommitRow, CommitSelectVia } from "@papote/plugin";
import { classes, type Native } from "../native";
import { Time } from "../meters/Meters";
import { useKeptScroll } from "../keptScroll";
import { COMMITS, LANE_COLORS, LANE_W, REF_LOOK, ROW_H } from "./gitLook";
import { graphLayout, graphWidth, shortHash, type GraphRow } from "./gitModel";
import { GIT_WORDS } from "./gitStrings";

export interface CommitListProps extends Native<HTMLUListElement> {
  label: string;
  commits: readonly CommitRow[];
  graph?: boolean;
  selected?: string;
  empty?: string;
  /** A press on a row (`click`) or the arrow keys, Home or End (`key`). */
  onSelect?: (hash: string, via: CommitSelectVia) => void;
  onActivate?: (hash: string) => void;
  /** The owner's name for this list (useKept.ts): the scroll place of the region it is in is kept under it. */
  keep?: string;
}

const colorOf = (lane: number): string => LANE_COLORS[lane % LANE_COLORS.length] ?? "text-muted";
const laneX = (lane: number): number => lane * LANE_W + LANE_W / 2;
const MID = ROW_H / 2;

/** The lanes of one row: lines through it, joining it, leaving it, and the commit's dot. */
function Lanes(props: { row: GraphRow; width: number; merge: boolean }) {
  return (
    <svg class={COMMITS.graph} width={props.width * LANE_W} height={ROW_H} viewBox={`0 0 ${props.width * LANE_W} ${ROW_H}`} aria-hidden="true">
      <For each={props.row.through}>
        {(lane) => <line class={colorOf(lane)} stroke="currentColor" stroke-width="2" x1={laneX(lane)} y1="0" x2={laneX(lane)} y2={ROW_H} />}
      </For>
      <For each={props.row.incoming}>
        {(lane) => <path class={colorOf(lane)} fill="none" stroke="currentColor" stroke-width="2" d={`M${laneX(lane)} 0 C${laneX(lane)} ${MID} ${laneX(props.row.lane)} 0 ${laneX(props.row.lane)} ${MID}`} />}
      </For>
      <For each={props.row.outgoing}>
        {(lane) => <path class={colorOf(lane)} fill="none" stroke="currentColor" stroke-width="2" d={`M${laneX(props.row.lane)} ${MID} C${laneX(props.row.lane)} ${ROW_H} ${laneX(lane)} ${MID} ${laneX(lane)} ${ROW_H}`} />}
      </For>
      <circle class={colorOf(props.row.lane)} cx={laneX(props.row.lane)} cy={MID} r={props.merge ? 3 : 4.5} fill={props.merge ? "var(--surface)" : "currentColor"} stroke="currentColor" stroke-width="2" />
    </svg>
  );
}

/** The index a key moves to from `index` among `count` commits, or null when it moves nothing. */
function keyTarget(key: string, index: number, count: number): number | null {
  if (key === "ArrowDown") return index + 1;
  if (key === "ArrowUp") return index - 1;
  if (key === "Home") return 0;
  return key === "End" ? count - 1 : null;
}

export function CommitList(props: CommitListProps) {
  const [own, rest] = splitProps(props, ["label", "commits", "graph", "selected", "empty", "onSelect", "onActivate", "keep", "class"]);
  // The list grows to its rows: the place kept is its scrolling region's.
  const keptRef = useKeptScroll(() => own.keep, { nearest: true });
  // A press selects at once; the view's `selected` takes over when it changes.
  const [local, setLocal] = createSignal<string>();
  createEffect(on(() => own.selected, () => { setLocal(undefined); }, { defer: true }));
  const current = () => local() ?? own.selected;
  const layout = createMemo(() => (own.graph ? graphLayout(own.commits) : []));
  const width = createMemo(() => graphWidth(layout()));
  // The row that takes the tab stop: the selected one, else the first.
  const stop = () => (own.commits.some((c) => c.hash === current()) ? current() : own.commits[0]?.hash);
  let list: HTMLUListElement | undefined;
  const select = (hash: string, via: CommitSelectVia) => {
    setLocal(hash);
    own.onSelect?.(hash, via);
  };
  // The second press of a double-click selects nothing new: the first did, and `activate` follows.
  const press = (e: MouseEvent, hash: string) => {
    if (e.detail > 1 && current() === hash) return;
    select(hash, "click");
  };
  const move = (to: number) => {
    const next = own.commits[Math.max(0, Math.min(own.commits.length - 1, to))];
    if (!next) return;
    select(next.hash, "key");
    queueMicrotask(() => { list?.querySelector<HTMLElement>(`[data-hash="${CSS.escape(next.hash)}"]`)?.focus(); });
  };
  const keys = (e: KeyboardEvent, index: number) => {
    const target = keyTarget(e.key, index, own.commits.length);
    if (target !== null) {
      e.preventDefault();
      move(target);
    } else if (e.key === "Enter") {
      e.preventDefault();
      const c = own.commits[index];
      if (c) own.onActivate?.(c.hash);
    }
  };
  return (
    <Show
      when={own.commits.length > 0}
      fallback={<ul {...rest} ref={keptRef} class={classes(COMMITS.list, own.class)} aria-label={own.label}><li class={COMMITS.empty}>{own.empty ?? GIT_WORDS.noCommits}</li></ul>}
    >
      <ul {...rest} ref={(el) => { list = el; keptRef(el); if (typeof rest.ref === "function") rest.ref(el); }} class={classes(COMMITS.list, own.class)} role="listbox" aria-label={own.label}>
        <For each={own.commits}>
          {(c, i) => (
            <li class={COMMITS.item} role="presentation">
              <button
                type="button"
                role="option"
                class={COMMITS.row}
                style={{ "block-size": `${ROW_H}px` }}
                data-hash={c.hash}
                aria-selected={current() === c.hash}
                tabindex={stop() === c.hash ? 0 : -1}
                onClick={(e) => { press(e, c.hash); }}
                onDblClick={() => { own.onActivate?.(c.hash); }}
                onKeyDown={(e) => { keys(e, i()); }}
              >
                <Show when={own.graph && layout()[i()]}>
                  {(row) => <Lanes row={row()} width={width()} merge={(c.parents?.length ?? 0) > 1} />}
                </Show>
                <span class={COMMITS.hash}>{shortHash(c.hash)}</span>{" "}
                <span class={COMMITS.subject} data-tone={c.tone}>{c.subject}</span>
                <Show when={(c.refs?.length ?? 0) > 0}>
                  {" "}
                  <span class={COMMITS.refs}>
                    <For each={c.refs}>{(r, n) => <>{n() > 0 ? " " : ""}<span class={REF_LOOK[r.kind ?? "branch"]}>{r.name}</span></>}</For>
                  </span>
                </Show>
                <Show when={c.author}>{" "}<span class={COMMITS.author}>{c.author}</span></Show>
                <Show when={c.at !== undefined}>
                  {" "}
                  <span class={COMMITS.time}><Time spec={{ at: c.at ?? 0, mode: "relative", until: null, done: "", precision: "minute" }} /></span>
                </Show>
              </button>
            </li>
          )}
        </For>
      </ul>
    </Show>
  );
}

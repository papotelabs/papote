// The header search's list (mockups search/redo 1 to 4): its sections (Recent, Best match, each
// kind with "Show all N", In the title / In the messages, Look further), each a labelled group of
// the listbox, then the notes of what is missing (PaletteNotes.tsx). Sections and rows are drawn
// by id, so an update redraws only what changed and a row keeps its place. The listbox holds only
// options: Recent's Clear and a missing kind's Retry are ones (the arrows and Enter reach them);
// "Show all N" is the pointer's way to the kind, hidden from assistive software, which reaches it
// as the keys do (Tab, the chips), its room kept so that it coming late moves nothing.
// Rows that came late for a section already shown are drawn in one continuing it, at the end
// ("Conversations, continued"), so no row moves under the pointer.

import { For, Show, createEffect, createMemo, on } from "solid-js";
import { COMMANDS, CONVERSATIONS, SETTINGS, WORKSPACES, type Hit, type Kind } from "../../keys/searchHits";
import type { Section } from "../../keys/searchLayout";
import {
  choosePaletteRow, narrowPalette, paletteChosen, paletteKinds, paletteLayout, paletteMissing, paletteOpen, paletteRows, paletteSelected,
} from "../../state/palette";
import { runHit } from "../../state/paletteRun";
import { ps, type PaletteKey } from "../../state/paletteStrings";
import { Button } from "../lib";
import { pressCounts } from "../lib/trustedPress";
import { HEAD, HEAD_ACTION, HEAD_COUNT, LIST, QUIET, QUIET_TEXT, RETRY, SHOW_ALL, SHOW_ALL_ROOM } from "./paletteLook";
import { PaletteRow } from "./PaletteRow";
import { ListNotes, NothingFound, TopNotes, missingText } from "./PaletteNotes";

/** A DOM id for a row: its key may hold any character. */
export const rowId = (index: number): string => `palette-row-${String(index)}`;

const NOUN: Record<string, PaletteKey> = {
  [COMMANDS]: "noun.commands", [WORKSPACES]: "noun.workspaces", [CONVERSATIONS]: "noun.conversations", [SETTINGS]: "noun.settings",
};

/** What a row of `kind` is, said in Best match and Recent. */
function nounOf(kind: string): string | null {
  const own = NOUN[kind];
  if (own !== undefined) return ps(own);
  return paletteKinds().find((k) => k.id === kind)?.label ?? null;
}

function headText(s: Section): string {
  // Late rows drawn below what was shown, under their section's name (keys/searchLayout.ts's mergeStable).
  if (s.continues !== null) return ps("section.continued", { section: headText({ ...s, continues: null }) });
  switch (s.type) {
    case "recent": return ps("section.recent");
    case "commands": return ps("section.commands");
    case "best": return ps("section.best");
    case "title": return ps("section.title");
    case "messages": return ps("section.messages");
    case "further": return ps("section.further");
    case "kind": return s.group ?? paletteKinds().find((k) => k.id === s.kind)?.label ?? "";
  }
}

/** A section where a "Show all" may come late (a kind's, in All): its heading keeps the room for it. */
function keepsShowAllRoom(s: Section, narrowed: string | null): boolean {
  return narrowed === null && s.type === "kind" && s.kind !== null && s.continues === null;
}

/**
 * An option of the list that is not a row (Recent's Clear, a kind's Retry): reached with the arrows
 * and run with Enter as the rows are; a press runs it only when it is the person's, on it
 * (ui/lib/trustedPress.ts), then gives the field its focus back, what was pressed being gone.
 */
function ListAction(props: { hit: Hit; id: string; class: string; label?: string; action: string; children: string; onPicked: () => void }) {
  let el: HTMLDivElement | undefined;
  return (
    <div
      ref={el}
      id={props.id}
      role="option"
      tabIndex={-1}
      class={props.class}
      aria-selected={paletteSelected()?.key === props.hit.key}
      aria-label={props.label}
      data-action={props.action}
      onPointerDown={(e) => { e.preventDefault(); }}
      onClick={(e) => {
        if (el === undefined || !pressCounts(e, el)) return;
        void runHit(props.hit);
        props.onPicked();
      }}
    >
      {props.children}
    </div>
  );
}

/**
 * `onPicked`: gives the field its focus back after a press that may remove what was pressed
 * ("Show all" narrows, Clear empties Recent, Retry asks again), as the kinds' chips do.
 */
export function PaletteList(props: { onPicked: () => void }) {
  const sections = createMemo(() => new Map(paletteLayout().sections.map((s) => [s.id, s])));
  const ids = createMemo(() => paletteLayout().sections.map((s) => s.id), undefined, { equals: (a, b) => a.length === b.length && a.every((x, i) => x === b[i]) });
  const index = createMemo(() => new Map(paletteRows().map((h, i) => [h.key, i])));
  const hits = createMemo(() => new Map(paletteRows().map((h) => [h.key, h])));
  const idOf = (key: string) => rowId(index().get(key) ?? 0);
  const refocus = () => { props.onPicked(); };

  // The pointer chooses a row only when it moved: a list drawn under a still pointer stays as it is.
  let last: { x: number; y: number } | null = null;
  createEffect(on(paletteOpen, () => { last = null; }));
  const moved = (e: PointerEvent): boolean => {
    const was = last;
    last = { x: e.clientX, y: e.clientY };
    if (Math.abs(e.movementX) > 0 || Math.abs(e.movementY) > 0) return true;
    return was !== null && (was.x !== e.clientX || was.y !== e.clientY);
  };
  /** The pointer over a row chooses it, the default row too (the list stops moving), once. */
  const hover = (key: string, e: PointerEvent) => {
    if (moved(e) && paletteChosen() !== key) choosePaletteRow(key);
  };

  const SectionView = (view: { id: string; at: number }) => {
    const s = () => sections().get(view.id);
    const headId = () => `palette-head-${String(view.at)}`;
    const keys = createMemo(() => s()?.hits.filter((h) => h.ref.type !== "clear-recent").map((h) => h.key) ?? [], undefined, { equals: (a, b) => a.length === b.length && a.every((x, i) => x === b[i]) });
    const nouns = () => { const t = s()?.type; return t === "best" || t === "recent"; };
    const clear = () => s()?.hits.find((h) => h.ref.type === "clear-recent");
    return (
      <Show when={s()}>
        {(sec) => (
          <div role="group" aria-labelledby={headId()} data-section={sec().type} data-kind={sec().kind ?? undefined} data-continues={sec().continues ?? undefined}>
            <div class={HEAD}>
              <span id={headId()}>{headText(sec())}</span>
              <Show when={sec().count}>{(n) => <span class={HEAD_COUNT}>{n()}</span>}</Show>
              <Show when={clear()}>
                {(c) => (
                  <ListAction hit={c()} id={idOf(c().key)} class={HEAD_ACTION} label={ps("recent.clearName")} action="clear-recent" onPicked={refocus}>
                    {ps("recent.clear")}
                  </ListAction>
                )}
              </Show>
              <Show
                when={sec().showAll !== null && sec().kind !== null ? sec() : null}
                fallback={
                  // The room "Show all" takes, kept: it coming late does not move the rows under the pointer.
                  <Show when={keepsShowAllRoom(sec(), paletteLayout().narrowed)}>
                    <span class={SHOW_ALL_ROOM} aria-hidden="true" data-part="show-all-room">{"\u00a0"}</span>
                  </Show>
                }
              >
                {(withAll) => (
                  // For the pointer: the keys narrow with Tab, and the kind's chip says its count.
                  <Button class={SHOW_ALL} emphasis="low" tabindex={-1} aria-hidden="true" data-action="show-all" onPress={() => { narrowPalette(withAll().kind); refocus(); }}>
                    {ps(withAll().atLeast ? "showAll.atLeast" : "showAll", { count: withAll().showAll ?? 0 })}
                  </Button>
                )}
              </Show>
            </div>
            <For each={keys()}>
              {(key) => {
                const hit = (): Hit | undefined => hits().get(key);
                return (
                  <Show when={hit()}>
                    {(h) => (
                      <PaletteRow
                        hit={h()}
                        id={idOf(key)}
                        selected={paletteSelected()?.key === key}
                        noun={nouns() ? nounOf(h().kind) : null}
                        onHover={(e) => { hover(key, e); }}
                        onRun={() => { void runHit(h()); }}
                      />
                    )}
                  </Show>
                );
              }}
            </For>
          </div>
        )}
      </Show>
    );
  };

  /** A kind Retry can ask again: its note, a group of the list holding Retry, after the rows. */
  const MissingView = (view: { kind: Kind }) => {
    const retry = () => paletteRows().find((h) => h.ref.type === "retry" && h.ref.kind === view.kind.id);
    const textId = () => `palette-missing-${String(index().get(retry()?.key ?? "") ?? 0)}`;
    return (
      <Show when={retry()}>
        {(r) => (
          <div role="group" aria-labelledby={textId()} class={QUIET} data-note="missing" data-kind={view.kind.id}>
            <span id={textId()} class={QUIET_TEXT}>{missingText(view.kind)}</span>
            <ListAction hit={r()} id={idOf(r().key)} class={RETRY} action="retry" onPicked={refocus}>{ps("retry")}</ListAction>
          </div>
        )}
      </Show>
    );
  };

  return (
    <div class={LIST} data-part="list">
      <TopNotes />
      <NothingFound />
      <div id="palette-list" role="listbox" aria-label={ps("results")}>
        <For each={ids()}>{(id, at) => <SectionView id={id} at={at()} />}</For>
        <For each={paletteMissing()}>{(k) => <MissingView kind={k} />}</For>
      </div>
      <ListNotes />
    </div>
  );
}

// The header search's list (mockups search/redo 1 to 4): its sections (Recent, Best match, each
// kind with "Show all N", In the title / In the messages, Look further), each a labelled group of
// the listbox, then the notes of what is missing (PaletteNotes.tsx). Sections and rows are drawn
// by id, so an update redraws only what changed and a row keeps its place. The listbox holds only
// options: Recent's Clear is one (the arrows and Enter reach it); "Show all N" is the pointer's way
// to the kind, hidden from assistive software, which reaches it as the keys do (Tab, the chips).
// Rows that came late for a section already shown are drawn in one continuing it, at the end
// ("Conversations, continued"), so no row moves under the pointer.

import { For, Show, createMemo } from "solid-js";
import { COMMANDS, CONVERSATIONS, SETTINGS, WORKSPACES, type Hit } from "../../keys/searchHits";
import type { Section } from "../../keys/searchLayout";
import { choosePaletteRow, narrowPalette, paletteKinds, paletteLayout, paletteRows, paletteSelected } from "../../state/palette";
import { runHit } from "../../state/paletteRun";
import { ps, type PaletteKey } from "../../state/paletteStrings";
import { Button } from "../lib";
import { pressCounts } from "../lib/trustedPress";
import { HEAD, HEAD_ACTION, HEAD_COUNT, LIST, SHOW_ALL } from "./paletteLook";
import { PaletteRow } from "./PaletteRow";
import { ListNotes, NothingFound, TopNotes } from "./PaletteNotes";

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

/**
 * `onPicked`: gives the field its focus back after a press that may remove what was pressed
 * ("Show all" narrows, Clear empties Recent), as the kinds' chips do.
 */
export function PaletteList(props: { onPicked: () => void }) {
  const sections = createMemo(() => new Map(paletteLayout().sections.map((s) => [s.id, s])));
  const ids = createMemo(() => paletteLayout().sections.map((s) => s.id), undefined, { equals: (a, b) => a.length === b.length && a.every((x, i) => x === b[i]) });
  const index = createMemo(() => new Map(paletteRows().map((h, i) => [h.key, i])));
  const hits = createMemo(() => new Map(paletteRows().map((h) => [h.key, h])));

  const refocus = () => { props.onPicked(); };

  const SectionView = (view: { id: string; at: number }) => {
    const s = () => sections().get(view.id);
    const headId = () => `palette-head-${String(view.at)}`;
    const keys = createMemo(() => s()?.hits.filter((h) => h.ref.type !== "clear-recent").map((h) => h.key) ?? [], undefined, { equals: (a, b) => a.length === b.length && a.every((x, i) => x === b[i]) });
    const nouns = () => { const t = s()?.type; return t === "best" || t === "recent"; };
    const clear = () => s()?.hits.find((h) => h.ref.type === "clear-recent");
    let clearEl: HTMLDivElement | undefined;
    return (
      <Show when={s()}>
        {(sec) => (
          <div role="group" aria-labelledby={headId()} data-section={sec().type} data-kind={sec().kind ?? undefined} data-continues={sec().continues ?? undefined}>
            <div class={HEAD}>
              <span id={headId()}>{headText(sec())}</span>
              <Show when={sec().count}>{(n) => <span class={HEAD_COUNT}>{n()}</span>}</Show>
              <Show when={clear()}>
                {(c) => (
                  // An option of the list, reached with the arrows and run with Enter as the rows are;
                  // a press runs it only when it is the person's, on it (ui/lib/trustedPress.ts).
                  <div
                    ref={clearEl}
                    id={rowId(index().get(c().key) ?? 0)}
                    role="option"
                    tabIndex={-1}
                    class={HEAD_ACTION}
                    aria-selected={paletteSelected()?.key === c().key}
                    aria-label={ps("recent.clearName")}
                    data-action="clear-recent"
                    onPointerDown={(e) => { e.preventDefault(); }}
                    onClick={(e) => {
                      if (clearEl === undefined || !pressCounts(e, clearEl)) return;
                      void runHit(c());
                      refocus();
                    }}
                  >
                    {ps("recent.clear")}
                  </div>
                )}
              </Show>
              <Show when={sec().showAll !== null && sec().kind !== null ? sec() : null}>
                {(withAll) => (
                  // For the pointer: the keys narrow with Tab, and the kind's chip says its count.
                  <Button class={SHOW_ALL} emphasis="low" tabindex={-1} aria-hidden="true" data-action="show-all" onPress={() => { narrowPalette(withAll().kind); refocus(); }}>
                    {ps("showAll", { count: withAll().showAll ?? 0 })}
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
                        id={rowId(index().get(key) ?? 0)}
                        selected={paletteSelected()?.key === key}
                        noun={nouns() ? nounOf(h().kind) : null}
                        onChoose={() => { choosePaletteRow(key); }}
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

  return (
    <div class={LIST} data-part="list">
      <TopNotes />
      <NothingFound />
      <div id="palette-list" role="listbox" aria-label={ps("results")}>
        <For each={ids()}>{(id, at) => <SectionView id={id} at={at()} />}</For>
      </div>
      <ListNotes onPicked={refocus} />
    </div>
  );
}

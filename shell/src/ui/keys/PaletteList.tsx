// The header search's list (mockups search/redo 1 to 4): its sections (Recent, Best match, each
// kind with "Show all N", In the title / In the messages, Look further), each a labelled group of
// the listbox, then the notes of what is missing (PaletteNotes.tsx). Sections and rows are drawn
// by id, so an update redraws only what changed and a row keeps its place.

import { For, Show, createMemo } from "solid-js";
import { COMMANDS, CONVERSATIONS, SETTINGS, WORKSPACES, type Hit } from "../../keys/searchHits";
import type { Section } from "../../keys/searchLayout";
import { choosePaletteRow, narrowPalette, paletteKinds, paletteLayout, paletteRows, paletteSelected } from "../../state/palette";
import { runHit } from "../../state/paletteRun";
import { ps, type PaletteKey } from "../../state/paletteStrings";
import { clearRecent } from "../../state/searchRecent";
import { keyPlace } from "../../state/keymap";
import { Button } from "../lib";
import { HEAD, HEAD_COUNT, LIST, SHOW_ALL } from "./paletteLook";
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

export function PaletteList() {
  const sections = createMemo(() => new Map(paletteLayout().sections.map((s) => [s.id, s])));
  const ids = createMemo(() => paletteLayout().sections.map((s) => s.id), undefined, { equals: (a, b) => a.length === b.length && a.every((x, i) => x === b[i]) });
  const index = createMemo(() => new Map(paletteRows().map((h, i) => [h.key, i])));
  const hits = createMemo(() => new Map(paletteRows().map((h) => [h.key, h])));

  const SectionView = (props: { id: string; at: number }) => {
    const s = () => sections().get(props.id);
    const headId = () => `palette-head-${String(props.at)}`;
    const keys = createMemo(() => s()?.hits.map((h) => h.key) ?? [], undefined, { equals: (a, b) => a.length === b.length && a.every((x, i) => x === b[i]) });
    const nouns = () => { const t = s()?.type; return t === "best" || t === "recent"; };
    return (
      <Show when={s()}>
        {(sec) => (
          <div role="group" aria-labelledby={headId()} data-section={sec().type} data-kind={sec().kind ?? undefined}>
            <div class={HEAD} id={headId()}>
              <span>{headText(sec())}</span>
              <Show when={sec().count}>{(n) => <span class={HEAD_COUNT}>{n()}</span>}</Show>
              <Show when={sec().type === "recent"}>
                <Button class={SHOW_ALL} emphasis="low" tabindex={-1} data-action="clear-recent" onPress={() => { clearRecent(keyPlace().workspace); }}>{ps("recent.clear")}</Button>
              </Show>
              <Show when={sec().showAll !== null && sec().kind !== null ? sec() : null}>
                {(withAll) => (
                  <Button class={SHOW_ALL} emphasis="low" tabindex={-1} data-action="show-all" onPress={() => { narrowPalette(withAll().kind); }}>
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
      <ListNotes />
    </div>
  );
}

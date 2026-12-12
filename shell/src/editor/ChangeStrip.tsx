// The change map along the editor's scroll bar (wiki: Code editor widget, "Extension points",
// `files.editor.changes`): a mark where each run of added or modified lines is in the whole file,
// and a tick where lines were removed, in the change gutter's colours. Buffer mode only. It is a
// picture of what the gutter already says, hidden from assistive software, and takes no pointer
// event: the scroll bar under it is clicked and dragged as before. Nothing is drawn without marks.

import { Index, Show, type JSX } from "solid-js";
import type { MapMark } from "./changeMap";
import { CMAP, CMAP_ADDED, CMAP_MODIFIED, CMAP_REMOVED } from "./look";

const MARK: Record<MapMark["kind"], string> = { added: CMAP_ADDED, modified: CMAP_MODIFIED, removed: CMAP_REMOVED };

/** A mark's place on the track: a tick centred on its edge, a bar from its first line; both kept inside the track. */
export function markStyle(m: MapMark): JSX.CSSProperties {
  if (m.kind === "removed") return { "inset-block-start": `clamp(0px, calc(${m.at * 100}% - 1px), calc(100% - 2px))` };
  return { "inset-block-start": `min(${m.at * 100}%, calc(100% - 2px))`, "block-size": `${m.size * 100}%` };
}

export function ChangeStrip(props: { marks: readonly MapMark[] }) {
  return (
    <Show when={props.marks.length > 0}>
      <div class={CMAP} aria-hidden="true" data-change-map>
        <Index each={props.marks}>{(m) => <span class={MARK[m().kind]} style={markStyle(m())} data-change={m().kind} />}</Index>
      </div>
    </Show>
  );
}

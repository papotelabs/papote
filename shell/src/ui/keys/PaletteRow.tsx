// One row of the header search (mockups search/redo 1 to 5): its icon, its title with what matched
// marked, where it is (a folder, Settings › …, the plugin) or the message it was found in, a
// conversation's state and time, its key, and ↵ on the row Enter runs. The field keeps the focus:
// a press runs, the pointer moving over a row chooses it (PaletteList.tsx).

import { Show, type JSX } from "solid-js";
import { COMMANDS, CONVERSATIONS, SETTINGS, type Hit } from "../../keys/searchHits";
import type { Mark } from "../../keys/searchRank";
import { keyLabel, onMac } from "../../plugins/keys";
import { formatWhen } from "../../state/format";
import { ps, psAround } from "../../state/paletteStrings";
import { StateChip } from "../dock/Dock";
import { LucideIcon } from "../lib";
import { pressCounts } from "../lib/trustedPress";
import { ENTER, KBD, LINE, LINE2, MARK, PLACE, ROW, ROW_ICON, ROW_TEXT, STATE, WHEN } from "./paletteLook";

/** `text` with `mark` drawn as a <mark>; the text alone when the mark does not hold in it. */
export function Marked(props: { text: string; mark: Mark | null }) {
  const m = () => {
    const at = props.mark;
    return at !== null && at.start < at.end && at.end <= props.text.length ? at : null;
  };
  return (
    <Show when={m()} fallback={props.text}>
      {(at) => (
        <>
          {props.text.slice(0, at().start)}
          <mark class={MARK}>{props.text.slice(at().start, at().end)}</mark>
          {props.text.slice(at().end)}
        </>
      )}
    </Show>
  );
}

/** "In a message: “…”", the match marked inside the quotes. */
function SnippetLine(props: { snippet: NonNullable<Hit["snippet"]> }) {
  const parts = () => psAround("inMessage", "text");
  return (
    <>
      {parts()[0]}
      <Marked text={props.snippet.text} mark={{ start: props.snippet.start, end: props.snippet.end }} />
      {parts()[1]}
    </>
  );
}

/**
 * The noun said before a row's place in Best match and Recent, or null: a Settings row's place
 * ("Settings › Papote › Appearance") already says what it is (mockups: "Settings › Workspace › Folder").
 */
export function placeNoun(kind: string, noun: string | null, detail: string | null): string | null {
  return kind === SETTINGS && detail !== null && detail !== "" ? null : noun;
}

/** Its place: "<noun> · <detail>", the query marked in the detail. */
function Place(props: { noun: string | null; detail: string | null; mark: Mark | null }) {
  const noun = () => props.noun ?? "";
  const detail = () => props.detail ?? "";
  const parts = () => psAround("place.pair", "detail", { noun: noun() });
  return (
    <Show when={detail() !== ""} fallback={noun()}>
      <Show when={noun() !== ""} fallback={<Marked text={detail()} mark={props.mark} />}>
        {parts()[0]}<Marked text={detail()} mark={props.mark} />{parts()[1]}
      </Show>
    </Show>
  );
}

export interface RowProps {
  hit: Hit;
  id: string;
  selected: boolean;
  /** What kind it is, said before its place (Best match, Recent: rows of every kind together). */
  noun: string | null;
  /** The pointer moved over it: the list decides whether that chooses it (PaletteList.tsx). */
  onHover: (e: PointerEvent) => void;
  onRun: () => void;
}

export function PaletteRow(props: RowProps): JSX.Element {
  const mac = onMac();
  const h = () => props.hit;
  /** Short places sit beside the title; the rest go under it. */
  const inline = () => h().kind === COMMANDS || h().kind === SETTINGS;
  const noun = () => placeNoun(h().kind, props.noun, h().detail);
  const hasPlace = () => (noun() ?? "") !== "" || (h().detail ?? "") !== "";
  const place = () => <Place noun={noun()} detail={h().detail} mark={h().detailMark ?? null} />;
  // A press runs the row only when it is the person's, on it (ui/lib/trustedPress.ts).
  let el: HTMLDivElement | undefined;
  return (
    <div
      ref={el}
      id={props.id}
      role="option"
      tabIndex={-1}
      class={ROW}
      aria-selected={props.selected}
      data-row={h().key.replace(/\n/g, ":")}
      onPointerDown={(e) => { e.preventDefault(); }}
      onPointerMove={(e) => { props.onHover(e); }}
      onClick={(e) => { if (el !== undefined && pressCounts(e, el)) props.onRun(); }}
    >
      <span class={ROW_ICON}><LucideIcon name={h().icon} /></span>
      <span class={ROW_TEXT}>
        <span class={LINE}>
          <Marked text={h().title} mark={h().mark} />
          <Show when={inline() && hasPlace()}><span class={PLACE}>{place()}</span></Show>
        </span>
        <Show when={!inline() && (h().snippet !== null || hasPlace())}>
          <span class={LINE2}>
            <Show when={h().snippet} fallback={place()}>{(s) => <SnippetLine snippet={s()} />}</Show>
          </span>
        </Show>
      </span>
      <Show when={h().kind === CONVERSATIONS ? h().state : null}>{(s) => <span class={STATE}><StateChip state={s()} /></span>}</Show>
      <Show when={h().when}>{(w) => <span class={WHEN}>{formatWhen(w())}</span>}</Show>
      <Show when={h().keys}>{(k) => <kbd class={KBD}>{keyLabel(k(), mac)}</kbd>}</Show>
      <span class={ENTER} aria-hidden="true"><Show when={props.selected}><kbd class={KBD}>{ps("key.enter")}</kbd></Show></span>
    </div>
  );
}

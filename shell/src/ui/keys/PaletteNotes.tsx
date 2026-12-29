// What the header search says beside its rows (mockup search/redo 4): not connected (what is still
// searched), no workspace, nothing found (and what was searched), "Type to search …", how many of
// a kind's matches are listed, "Still searching Files…", "Files did not answer in time" (with
// Retry, drawn in the list: PaletteList.tsx); and the footer: the keys (↵ only when Enter runs
// something), then the count or what the search waits on.

import { For, Show, createMemo } from "solid-js";
import { allCount, chipCount, kindsIn } from "../../keys/kindResults";
import { COMMANDS, type Kind } from "../../keys/searchHits";
import { rowsOf } from "../../keys/searchLayout";
import { listText } from "../../state/catalog";
import { connection } from "../../state/client";
import { keyPlace } from "../../state/keymap";
import { workspaceName } from "../../state/paletteNameHits";
import { paletteFound, paletteKinds, paletteLayout, paletteMissing, paletteNarrowed, paletteQuery, paletteSelected } from "../../state/palette";
import { ps, psAround, psCount, type PaletteKey } from "../../state/paletteStrings";
import { LucideIcon, Spinner } from "../lib";
import { AtLeast } from "./PaletteCount";
import { FOOT, FOOT_ITEM, FOOT_ITEM_WIDE, FOOT_STATUS, KBD, NONE, NONE_TEXT, NONE_TITLE, OFFLINE, QUIET, QUIET_TEXT } from "./paletteLook";

const connected = () => connection.status().kind === "ready";

/** The kinds the text on screen was asked of: all, or the one narrowed to. */
function askedKinds(): Kind[] {
  const n = paletteNarrowed();
  return n === null ? paletteKinds() : paletteKinds().filter((k) => k.id === n);
}

const labels = (kinds: readonly Kind[]) => listText(kinds.map((k) => k.label));

/**
 * Nothing found for the text on screen, every kind asked having answered: never said of a kind
 * that did not (narrowed to it, the notes say only that it is missing).
 */
function nothingFound(): boolean {
  const layout = paletteLayout();
  if (layout.query === "" || !layout.settled || !rowsOf(layout).every((h) => h.secondary)) return false;
  return askedKinds().some((k) => paletteFound().get(k.id)?.status === "ready");
}

export function TopNotes() {
  return (
    <>
      <Show when={!connected()}>
        <output class={OFFLINE} data-note="offline">
          <LucideIcon name="circle-alert" />
          <span><strong>{ps("offline.title")}</strong> {ps("offline.text")}</span>
        </output>
      </Show>
      <Show when={keyPlace().workspace === null && paletteQuery().trim() !== ""}>
        <p class={QUIET} data-note="no-workspace">{ps("noWorkspace")}</p>
      </Show>
    </>
  );
}

export function NothingFound() {
  const searched = () => {
    const kinds = labels(askedKinds().filter((k) => paletteFound().get(k.id)?.status === "ready"));
    const ws = keyPlace().workspace;
    return ws === null ? ps("nothing.searchedNone", { kinds }) : ps("nothing.searched", { kinds, workspace: workspaceName(ws) });
  };
  const title = () => {
    const query = paletteLayout().query;
    const n = paletteNarrowed();
    const kind = n === null ? undefined : paletteKinds().find((k) => k.id === n);
    return kind ? ps("nothing.kind", { kind: kind.label, query }) : ps("nothing", { query });
  };
  return (
    <Show when={nothingFound()}>
      <output class={NONE} data-note="nothing">
        <span class={NONE_TITLE}>{title()}</span>
        <Show when={paletteNarrowed() === null}><span class={NONE_TEXT}>{searched()}</span></Show>
      </output>
    </Show>
  );
}

/** "Files did not answer in time, so its results are missing.", or that it could not search. */
export function missingText(k: Kind): string {
  return ps(paletteFound().get(k.id)?.status === "failed" ? "failed" : "timeout", { kind: k.label });
}

/**
 * The notes under the list. A missing kind Retry can ask again is said in the list itself, with
 * its Retry an option (PaletteList.tsx); one it cannot, here.
 */
export function ListNotes() {
  const query = () => paletteQuery().trim();
  const narrowedKind = () => paletteKinds().find((k) => k.id === paletteNarrowed());
  const waiting = createMemo(() => (query() === "" ? [] : kindsIn(askedKinds(), paletteFound(), "waiting")));
  const missing = createMemo(() => paletteMissing().filter((k) => paletteFound().get(k.id)?.noRetry === true));
  const listed = createMemo(() => {
    const k = narrowedKind();
    const r = k ? paletteFound().get(k.id) : undefined;
    // Rows kept from an earlier ask while it is asked again are counted once it is done.
    if (r === undefined || r.status === "waiting" || r.hits.length === 0 || query() === "") return null;
    const shown = r.hits.filter((h) => !h.secondary).length;
    const atLeast = r.partial === true;
    return shown < r.total || atLeast ? { shown, total: r.total, atLeast } : null;
  });
  return (
    <>
      <Show when={query() === "" && narrowedKind() && paletteNarrowed() !== COMMANDS ? narrowedKind() : null}>
        {(k) => <p class={QUIET} data-note="type-to">{ps("typeTo", { kind: k().label })}</p>}
      </Show>
      <Show when={listed()}>
        {(l) => (
          <p class={QUIET} data-note="listed">
            <Show when={l().atLeast} fallback={ps("listed", { shown: l().shown, total: l().total })}>
              <AtLeast count={l().total} around={psAround("listed", "total", { shown: l().shown })} />
            </Show>
          </p>
        )}
      </Show>
      <Show when={waiting().length > 0}>
        <p class={QUIET} data-note="searching"><Spinner label={ps("searching", { kinds: labels(waiting()) })} /></p>
      </Show>
      <For each={missing()}>
        {(k) => (
          <p class={QUIET} data-note="missing" data-kind={k.id}>
            <span class={QUIET_TEXT}>{missingText(k)}</span>
          </p>
        )}
      </For>
    </>
  );
}

function Hint(props: { keyText: PaletteKey; text: PaletteKey; wide?: boolean }) {
  return (
    <span class={props.wide === true ? FOOT_ITEM_WIDE : FOOT_ITEM}>
      <kbd class={KBD}>{ps(props.keyText)}</kbd>
      {ps(props.text)}
    </span>
  );
}

/** What the footer says: a word, or the count (`around`: its words when it is only a lower bound). */
type FootStatus = { text: string; count: number; around: readonly [string, string] | null };

export function PaletteFoot() {
  const status = createMemo<FootStatus | null>(() => {
    const q = paletteQuery();
    const word = (text: string): FootStatus => ({ text, count: 0, around: null });
    if (!connected()) return word(ps("foot.offline"));
    if (q.trim() === "") return null;
    const kinds = askedKinds();
    if (kindsIn(kinds, paletteFound(), "waiting").length > 0) return word(ps("foot.searching"));
    const n = paletteNarrowed();
    const c = n === null ? allCount(kinds, paletteFound(), q) : chipCount(paletteFound().get(n), q);
    const count = c.count ?? 0;
    // A kind that did not answer but shows rows kept from an earlier ask is counted, not "without" (its note says it is missing).
    const without = [...kindsIn(kinds, paletteFound(), "timeout"), ...kindsIn(kinds, paletteFound(), "failed")]
      .filter((k) => (paletteFound().get(k.id)?.hits.length ?? 0) === 0);
    const values = { kinds: labels(without) };
    const some = without.length > 0;
    const text = psCount(some ? "count.without" : "count.results", count, values);
    // Only a lower bound: "252+ results", said "252 or more results".
    return { text, count, around: c.atLeast ? psAround(some ? "count.without.other" : "count.results.other", "count", values) : null };
  });
  return (
    <div class={FOOT} data-part="foot">
      <Hint keyText="key.choose" text="foot.choose" wide />
      <Show when={paletteSelected() !== null}><Hint keyText="key.enter" text={nothingFound() ? "foot.search" : "foot.open"} /></Show>
      <Hint keyText="key.tab" text="foot.next" />
      <Show when={paletteNarrowed() !== null}><Hint keyText="key.backspace" text="foot.all" wide /></Show>
      <Hint keyText="key.esc" text="foot.close" />
      <Show when={status()}>
        {(s) => (
          <output class={FOOT_STATUS}>
            <Show when={s().around} fallback={s().text}>{(around) => <AtLeast count={s().count} around={around()} />}</Show>
          </output>
        )}
      </Show>
    </div>
  );
}

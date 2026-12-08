// The find bar on a buffer (wiki: Code editor widget, "The find bar", buffer mode): the matches
// are counted in the shell, unsaved edits included, with no round trip; next, previous and
// replace are CodeMirror's commands, given the query. Replace all is one transaction.

import { findNext, findPrevious, replaceAll, replaceNext } from "@codemirror/search";
import { EditorSelection } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";
import type { FindOptions } from "@papote/plugin";
import type { SearchQuery } from "@codemirror/search";
import { createEffect, createMemo, createSignal, on, onCleanup, untrack } from "solid-js";
import { currentMatch, invalidRegexp, queryOf, scanMatches, setFindMarks, thinned, useQuery, type FindEngine, type FindModel, type MatchList } from "./find";
import { throttle } from "./throttle";

/** How long typing in the query settles before the buffer is counted again (the count runs on the UI thread). */
const QUERY_SETTLE_MS = 150;

export interface BufferFindProps {
  view: EditorView;
  model: FindModel;
  readOnly: () => boolean;
  /** Rises when the text changes (debounced by the widget while the bar is open). */
  docTick: () => number;
  /** Rises when the selection moves. */
  selTick: () => number;
  onFind: (payload: { query: string; options: FindOptions; open: boolean; count?: number }) => void;
}

export function createBufferFind(props: BufferFindProps): FindEngine {
  const query = createMemo(() => queryOf({ query: props.model.query, replace: props.model.replace, options: { ...props.model.options } }));
  const invalid = () => invalidRegexp(props.model);
  // The query the matches are counted for: typing in the bar scans at most once per QUERY_SETTLE_MS.
  const [counted, setCounted] = createSignal<SearchQuery>(untrack(query));
  const settle = throttle((q: SearchQuery) => { setCounted(q); }, QUERY_SETTLE_MS, false);
  createEffect(on(query, (q) => { settle(q); }, { defer: true }));
  onCleanup(() => { settle.cancel(); });
  const matches = createMemo<MatchList>(() => {
    props.docTick();
    return scanMatches(props.view.state, counted());
  });
  const current = createMemo(() => {
    props.selTick();
    const main = props.view.state.selection.main;
    return currentMatch(matches().ranges, main.from, main.to);
  });

  // CodeMirror's commands (next, replace) read the query from its state.
  createEffect(on(query, (q) => { useQuery(props.view, q); }));
  createEffect(() => { props.view.dispatch({ effects: setFindMarks.of({ ranges: matches().ranges, current: current() }) }); });
  onCleanup(() => { props.view.dispatch({ effects: setFindMarks.of({ ranges: [], current: -1 }) }); });
  createEffect(() => {
    const payload = { query: props.model.query, options: { ...props.model.options }, open: true };
    props.onFind(invalid() ? payload : { ...payload, count: matches().total });
  });

  /** Where each match's line sits along the scroll bar, as a fraction; the current one apart. */
  const ruler = createMemo(() => {
    const doc = props.view.state.doc;
    const ranges = matches().ranges;
    const at = (from: number) => (doc.lineAt(from).number - 1) / Math.max(1, doc.lines);
    const cur = ranges[current()];
    return { marks: thinned(ranges.map((r) => at(r.from))), current: cur ? at(cur.from) : null };
  });

  return {
    invalid,
    total: () => matches().total,
    capped: () => matches().capped,
    current,
    progress: () => null,
    failure: () => null,
    ruler,
    changed() {
      // The first match at or after the selection, wrapping to the top.
      const from = props.view.state.selection.main.from;
      const list = matches().ranges;
      const hit = list.find((r) => r.from >= from) ?? list[0];
      if (hit) props.view.dispatch({ selection: EditorSelection.single(hit.from, hit.to), scrollIntoView: true, userEvent: "select.search" });
    },
    go(forward) {
      if (props.model.query === "" || invalid()) return;
      if (forward) findNext(props.view);
      else findPrevious(props.view);
    },
    canReplace: () => !props.readOnly(),
    replaceNext() { replaceNext(props.view); },
    replaceAll() { replaceAll(props.view); },
  };
}

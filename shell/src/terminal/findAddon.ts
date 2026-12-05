// xterm's search add-on as find's `Searcher` (find.ts), loaded with xterm (xtermLoad.ts). Every
// match is marked, on the screen and on the scroll bar's overview ruler, in the `--term-find*`
// colours read when a search runs (so a theme switch draws them again).

import type { ISearchOptions, SearchAddon } from "@xterm/addon-search";
import type { FindColours, Searcher } from "./find";

export function addonSearcher(addon: SearchAddon, colours: () => FindColours): Searcher {
  return {
    step(query, o, forward, incremental) {
      const c = colours();
      const options: ISearchOptions = {
        caseSensitive: o.caseSensitive,
        wholeWord: o.wholeWord,
        regex: o.regexp,
        incremental,
        decorations: {
          matchBackground: c.match,
          matchOverviewRuler: c.ruler,
          activeMatchBackground: c.current,
          activeMatchColorOverviewRuler: c.currentRuler,
        },
      };
      if (forward) addon.findNext(query, options);
      else addon.findPrevious(query, options);
    },
    clear() { addon.clearDecorations(); },
    onResults(fn) {
      const sub = addon.onDidChangeResults((e) => { fn({ index: e.resultIndex, count: e.resultCount }); });
      return () => { sub.dispose(); };
    },
  };
}

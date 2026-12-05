// A view's `find.open` on the code editor (wiki: Code editor widget, "The find bar"): it fills the
// bar with its query as literal text and never turns regular expressions on, since CodeMirror's
// search runs on the UI thread, where a backtracking pattern would hang the window (as the
// terminal's and the log's find).

import { createRoot } from "solid-js";
import { describe, expect, it } from "vitest";
import { createFindModel, openFindFrom, viewFindOptionsOf } from "../src/editor/find";

describe("a view's find.open", () => {
  it("takes only a command's boolean options, never its regexp", () => {
    expect(viewFindOptionsOf({ caseSensitive: true, regexp: "yes", other: 1 }, false)).toEqual({ caseSensitive: true });
    expect(viewFindOptionsOf("x", false)).toEqual({});
    expect(viewFindOptionsOf({ regexp: true, wholeWord: true }, true)).toEqual({ wholeWord: true, regexp: false });
    expect(viewFindOptionsOf({ regexp: true }, false)).toEqual({});
  });

  it("opens the bar with the query as literal text, even when the person had regexps on", () => {
    createRoot((dispose) => {
      const [find, setFind] = createFindModel();
      openFindFrom(setFind, { query: "(a+)+$", options: { regexp: true, caseSensitive: true }, replace: true });
      expect({ open: find.open, showReplace: find.showReplace, query: find.query, options: { ...find.options } }).toEqual({
        open: true,
        showReplace: true,
        query: "(a+)+$",
        options: { caseSensitive: true, wholeWord: false, regexp: false },
      });

      setFind("options", "regexp", true);
      openFindFrom(setFind, { query: "x.*y", options: { regexp: true } });
      expect(find.options.regexp).toBe(false);
      expect(find.showReplace).toBe(false);
      dispose();
    });
  });

  it("leaves the person's regexp as it is when the view sets no query", () => {
    createRoot((dispose) => {
      const [find, setFind] = createFindModel();
      setFind({ query: "a+", options: { caseSensitive: false, wholeWord: false, regexp: true } });
      openFindFrom(setFind, { options: { regexp: false, wholeWord: true } });
      expect({ query: find.query, ...find.options }).toEqual({ query: "a+", caseSensitive: false, wholeWord: true, regexp: true });
      openFindFrom(setFind, { options: { regexp: true } });
      expect(find.options.regexp).toBe(true);
      dispose();
    });
  });
});

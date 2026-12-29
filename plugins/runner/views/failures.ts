// How the Runner's views tell a failure (plugin authoring guide › Failures and starts go through
// toasts; wiki: UI guidelines › Patterns, Whole-tab states): a read that failed is a danger toast
// with the reason and Retry, told once and not at each poll (the toolkit's `ReadTeller`); its place
// keeps what was read before, or says what is missing in the muted colour with Retry (`notLoaded`
// in a Dashboard panel, `notLoadedPage` in the tab). A panel's refused action is a toast too.

import { wordedTellers } from "@papote/plugin-common/failures";
import type { Key } from "./strings.ts";

/** The toasts' ids: a failure told again replaces its toast. */
export const TOAST = {
  scripts: "runner-scripts",
  runs: "runner-panel-runs",
  quick: "runner-quick-scripts",
  quickAct: "runner-quick-act",
  quickSave: "runner-quick-save",
} as const;

/** The tellers in the Runner's words: `again` is Retry as a `ReadTeller` takes it. */
export const { again, tell, notLoaded, notLoadedPage } = wordedTellers<Key>("retry");

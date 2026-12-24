// How the QA views tell a failure (plugin authoring guide › Failures and starts go through
// toasts): never as text in their layout. A read that failed is a danger toast with what failed,
// the backend's own words and Retry (the toolkit's `ReadTeller`); the page says what is missing in
// the muted colour, with Retry (`notLoadedPage`). A change refused (ignore, restore) is a toast
// too, with no Retry.

import { wordedTellers } from "@papote/plugin-common/failures";
import type { Key } from "./strings.ts";

/** The toasts' ids: a failure told again replaces its toast, an end replaces its start. */
export const TOAST = {
  load: "qa-tab-load",
  ignore: "qa-ignore",
  restore: "qa-restore",
  markFixed: "qa-mark-fixed",
  fix: "qa-fix",
  run: "qa-run",
  delete: "qa-delete",
  folder: "qa-folder",
  move: "qa-move",
} as const;

/** The tellers in the QA's words: `again` is Retry as a `ReadTeller` takes it. */
export const { again, tell, notLoadedPage } = wordedTellers<Key>("retry");

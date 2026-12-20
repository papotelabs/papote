// How the Wiki views tell a failure (plugin authoring guide › Failures and starts go through
// toasts): never as text in their layout. A read that failed is a danger toast with what failed,
// the backend's own words and Retry (the toolkit's `ReadTeller`), and its place says what is
// missing, in the muted colour, with Retry (`notLoaded` in the Pages pane, `notLoadedPage` in the
// tab). A change refused (a name taken, a page not added, saved or deleted) is a toast too (`tell`),
// with no Retry: the form or the dialog stays open, and the person does it again. What the wiki is
// (no folder, no pages, no page of that name, a heading the page lacks) is a state, drawn where it stands.
//
// A write tells its start only once it has run for SLOW_MS (the toolkit's `tellWrite`): "Saving …",
// then how it ended in the place of that toast (same id).

import { wordedTellers } from "@papote/plugin-common/failures";
import type { Key } from "./strings.ts";

/** The toasts' ids: a failure told again replaces its toast, an end replaces its start. */
export const TOAST = {
  list: "wiki-tab-list",
  page: "wiki-page",
  newPage: "wiki-new-page",
  settings: "wiki-settings",
  sources: "wiki-sources",
  remove: "wiki-delete",
  adopt: "wiki-adopt",
  removeUnlisted: "wiki-delete-unlisted",
  paneList: "wiki-pane-list",
  search: "wiki-search",
} as const;

/** The tellers in the Wiki's words: `again` is Retry as a `ReadTeller` takes it. */
export const { again, tell, notLoaded, notLoadedPage } = wordedTellers<Key>("retry");

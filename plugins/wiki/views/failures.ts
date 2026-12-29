// How the Wiki views tell what a read or a write came to (plugin authoring guide › Failures and
// starts go through toasts). A read that failed is a danger toast with what failed, the backend's own
// words and Retry (the toolkit's `ReadTeller`), and its place says what is missing, in the muted
// colour, with Retry (`notLoaded` in the Pages pane, `notLoadedPage` in the tab). A value typed that
// will not do is said under its field; a write a dialog asked for and the backend refused is the
// dialog's `error`, the dialog staying open (views/forms.ts). A write asked outside a form (a delete
// confirmed, an adoption, a source removed) that is refused is a toast (`tell`), with no Retry. What
// the wiki is (no folder, no pages, no page of that name, a heading the page lacks) is a state,
// drawn where it stands. A write that worked says so in one short success toast.
//
// A write with no dialog to be busy in tells its start only once it has run for SLOW_MS (`writing`):
// "Saving …", then how it ended in the place of that toast (same id).

import { wordedTellers } from "@papote/plugin-common/failures";
import { SLOW_MS, fail, started, toast } from "@papote/plugin/view";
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
  write: "wiki-write",
  paneList: "wiki-pane-list",
  search: "wiki-search",
} as const;

/** The tellers in the Wiki's words: `again` is Retry as a `ReadTeller` takes it. */
export const { again, tell, notLoaded, notLoadedPage } = wordedTellers<Key>("retry");

/** A write that worked, in the toast `id`: in the place of its start's, when that was told. */
export function succeeded(id: string, text: string): void {
  toast(text, { id, tone: "success" });
}

/** How a write with no dialog ends. */
export interface Writing {
  done(text: string): void;
  failed(text: string): void;
}

/** Follows a write with no dialog: `starting` is told in the toast `id` once it has run for SLOW_MS, its end in the same toast. */
export function writing(id: string, starting: string): Writing {
  const timer = setTimeout(() => started(starting, { id }), SLOW_MS);
  return {
    done(text) {
      clearTimeout(timer);
      succeeded(id, text);
    },
    failed(text) {
      clearTimeout(timer);
      fail(text, { id });
    },
  };
}

// How the Mockups views tell what a read or a write came to (plugin authoring guide › Failures and
// starts go through toasts). A read that failed is a danger toast with what failed, the backend's own
// words and Retry (the toolkit's `ReadTeller`), and its place says what is missing, in the muted
// colour, with Retry (`notLoaded` in the Mockups pane, `notLoadedPage` in the tab). A name that will
// not do is said under its field; a write a dialog asked for and the backend refused is the dialog's
// `error`, the dialog staying open (views/forms.ts); a delete refused is a toast (`tell`), with no
// Retry. Each dialog is `busy` while its write runs. What the mockups are (no folder, no mockup of
// that name, a source that cannot be drawn live) is a state, drawn where it stands. A write that
// worked says so in one short success toast (`succeeded`).

import { wordedTellers } from "@papote/plugin-common/failures";
import { toast } from "@papote/plugin/view";
import type { Key } from "./strings.ts";

/** The toasts' ids: a failure told again replaces its toast. */
export const TOAST = {
  list: "mockups-tab-list",
  mockup: "mockups-mockup",
  create: "mockups-new",
  move: "mockups-move",
  remove: "mockups-delete",
  paneList: "mockups-pane-list",
} as const;

/** The tellers in the Mockups' words: `again` is Retry as a `ReadTeller` takes it. */
export const { again, tell, notLoaded, notLoadedPage } = wordedTellers<Key>("retry");

/** A write that worked, in the toast `id`. */
export function succeeded(id: string, text: string): void {
  toast(text, { id, tone: "success" });
}

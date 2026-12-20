// How the Mockups views tell a failure (plugin authoring guide › Failures and starts go through
// toasts): never as text in their layout. A read that failed is a danger toast with what failed,
// the backend's own words and Retry (the toolkit's `ReadTeller`), and its place says what is
// missing, in the muted colour, with Retry (`notLoaded` in the Mockups pane, `notLoadedPage` in the
// tab). A change refused (a mockup with no name, one not made, saved or deleted) is a toast too
// (`tell`), with no Retry: the dialog stays open, and the person does it again. What the mockups
// are (no folder, no mockup of that name, a source that cannot be drawn live) is a state, drawn
// where it stands.
//
// A write tells its start only once it has run for SLOW_MS (the toolkit's `tellWrite`): "Saving …",
// then how it ended in the place of that toast (same id).

import { wordedTellers } from "@papote/plugin-common/failures";
import type { Key } from "./strings.ts";

/** The toasts' ids: a failure told again replaces its toast, an end replaces its start. */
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

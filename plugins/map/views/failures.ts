// How the Map views tell a failure (plugin authoring guide › Failures and starts go through
// toasts): never as text in their layout. A read that failed (the places, the map's image) is a
// danger toast with what failed, the backend's own words and Retry (the toolkit's `ReadTeller`),
// and the places' place says what is missing, in the muted colour, with Retry (`notLoaded` in the
// Dashboard panel, `notLoadedPage` in the tab). A change refused (a form field that is wrong, a
// place not saved or not deleted) is a toast too (`tell`), with no Retry: the form stays open, and
// the person does it again. What a place is (no longer on the map) is a state, drawn where it stands.
//
// A write tells its start only once it has run for SLOW_MS (the toolkit's `tellWrite`): "Saving …",
// then how it ended in the place of that toast (same id).

import { wordedTellers } from "@papote/plugin-common/failures";
import type { Key } from "./strings.ts";

/** The toasts' ids: a failure told again replaces its toast, an end replaces its start. */
export const TOAST = {
  places: "map-tab-places",
  image: "map-image",
  save: "map-save",
  remove: "map-delete",
  panelPlaces: "map-panel-places",
} as const;

/** The tellers in the Map's words: `again` is Retry as a `ReadTeller` takes it. */
export const { again, tell, notLoaded, notLoadedPage } = wordedTellers<Key>("retry");

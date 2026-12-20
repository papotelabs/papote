// How the Calendar views tell a failure (plugin authoring guide › Failures and starts go through
// toasts): never as text in their layout. The events not read (the call failed, or the backend
// says events.json cannot be read) are a danger toast with what failed, the backend's own words and
// Retry (the toolkit's `ReadTeller` over `readEvents`), and their place says what is missing, in
// the muted colour, with Retry (`notLoaded` in the Dashboard panel, `notLoadedPage` in the tab). A
// change refused (a field of the form that is wrong, an event not saved or not deleted) is a toast
// too (`tell`), with no Retry: the form stays open, and the person does it again. What the calendar
// is (no event on a day, later events too many to read at once) is a state, drawn where it stands.
//
// A write tells its start only once it has run for SLOW_MS (the toolkit's `tellWrite`): "Saving …",
// then how it ended in the place of that toast (same id).

import { wordedTellers } from "@papote/plugin-common/failures";
import { call, reason } from "@papote/plugin/view";
import type { Day } from "./dates.ts";
import { readListed, type Listed } from "./model.ts";
import type { Key, Strings } from "./strings.ts";

/** The toasts' ids: a failure told again replaces its toast, an end replaces its start. */
export const TOAST = {
  events: "calendar-tab-events",
  save: "calendar-save",
  remove: "calendar-delete",
  panelEvents: "calendar-panel-events",
} as const;

/** The file the backend keeps the events in, as the person knows it. */
const FILE = ".papote/calendar/events.json";

/** The events from `from` to `to` as the backend lists them; or why they could not be read, as the toast says it. */
export async function readEvents(s: Strings, from: Day | undefined, to: Day | undefined): Promise<Listed | string> {
  try {
    const answer = readListed(await call<unknown>("list", { from, to }));
    if (!answer) return s.t("readFailed", { reason: s.t("backendOther") });
    return answer.problem === null ? answer : s.t("unreadable", { file: FILE, reason: answer.problem });
  } catch (error) {
    return s.t("readFailed", { reason: reason(error) });
  }
}

/** The tellers in the Calendar's words: `again` is Retry as a `ReadTeller` takes it. */
export const { again, tell, notLoaded, notLoadedPage } = wordedTellers<Key>("retry");

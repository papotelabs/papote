// How the Runner tab tells a failed read (plugin authoring guide › Failures and starts go through
// toasts; wiki: UI guidelines › Patterns, Whole-tab states): a danger toast with the reason and
// Retry, told once and not at each poll (the toolkit's `ReadTeller`); its place keeps what was read
// before, or says what is missing in the muted colour with Retry (`notLoadedPage`).

import { wordedTellers } from "@papote/plugin-common/failures";
import type { Key } from "./strings.ts";

/** The toast's id: a failure told again replaces its toast. */
export const TOAST = { scripts: "runner-scripts" } as const;

/** The tellers in the Runner's words: `again` is Retry as a `ReadTeller` takes it. */
export const { again, notLoadedPage } = wordedTellers<Key>("retry");

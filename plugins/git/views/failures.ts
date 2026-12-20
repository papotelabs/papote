// How the Git views tell a failure (plugin authoring guide › Failures and starts go through
// toasts): never as text in their layout. The failure is a danger toast with the backend's own
// words and Retry (`tell`); the place that could not load says what is missing, in the muted
// colour, with Retry (`notLoaded` in a pane or under a header, `notLoadedPage` for a whole view).
// What a folder is (not a repository, git missing, a ref the repository lacks) is a state, drawn
// where it stands; git's `timeout` and `failed` are failures, as a call that failed is.

import { wordedTellers } from "@papote/plugin-common/failures";
import type { ElementNode, Outcome } from "@papote/plugin/view";
import type { Key, Words } from "./strings.ts";

/** The states of an answer that say the read failed, not what the folder is. */
export const failedState = (state: string): boolean => state === "timeout" || state === "failed";

/** Why a read gave nothing to draw: the call's own failure, or git's with its sentence; null when it gave something. */
export function failureOf(w: Words, read: Outcome<unknown>): string | null {
  if (!read.ok) return read.reason;
  const { state, message } = typeof read.value === "object" && read.value !== null ? (read.value as { state?: unknown; message?: unknown }) : {};
  if (typeof state !== "string" || !failedState(state)) return null;
  const said = typeof message === "string" ? message : "";
  // `failed` says no more than the toast of the read does: git's own sentence alone.
  return state === "failed" && said !== "" ? said : w.t("stateFailed", { state: w.maybe(`state.${state}`, state), message: said });
}

/** The tellers in Git's words: a failure's toast, and the place or the whole view that could not load. */
export const { tell, notLoaded, notLoadedPage } = wordedTellers<Key>("retry");

/** The repository's changes not read because git itself failed (`failedState`): the empty state, with the state's hint. */
export function repositoryNotLoaded(w: Words, state: string, retry: () => void): ElementNode {
  return notLoadedPage(w, "missing.repository", retry, { hint: w.maybe(`hint.${state}`, "") });
}

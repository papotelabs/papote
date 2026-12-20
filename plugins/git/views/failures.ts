// How the Git views tell a failure (plugin authoring guide › Failures and starts go through
// toasts): never as text in their layout. The failure is a danger toast with the backend's own
// words and Retry (`tell`); the place that could not load says what is missing, in the muted
// colour, with Retry (`notLoaded` in a pane or under a header, `notLoadedPage` for a whole view).
// What a folder is (not a repository, git missing, a ref the repository lacks) is a state, drawn
// where it stands; git's `timeout` and `failed` are failures, as a call that failed is.

import { el, fail, type ElementNode, type Outcome } from "@papote/plugin/view";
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

/** Tells a failure in a toast: `id` is the failure's own, so told again it replaces its toast; `retry` adds the Retry button. */
export function tell(w: Words, id: string, text: string, retry?: () => void): void {
  fail(text, retry === undefined ? { id } : { id, action: { label: w.t("retry"), run: retry } });
}

function retryButton(w: Words, retry: () => void): ElementNode {
  return el("ui-button", { size: "small", emphasis: "low", icon: "refresh-cw" }, [w.t("retry")], { press: retry });
}

/** A place that could not load, in a pane or under a page's header: what is missing, and Retry. */
export function notLoaded(w: Words, what: Key, retry: () => void): ElementNode {
  return el("ui-stack", { gap: 1 }, [el("ui-text", { emphasis: "low", size: "small" }, [w.t(what)]), el("ui-row", {}, [retryButton(w, retry)])]);
}

/** A whole view that could not load: the empty state, with Retry; `hint`: what may help, never the error. */
export function notLoadedPage(w: Words, what: Key, retry: () => void, hint = ""): ElementNode {
  return el("ui-empty", hint === "" ? { title: w.t(what) } : { title: w.t(what), text: hint }, [retryButton(w, retry)]);
}

/** The repository's changes not read because git itself failed (`failedState`): the empty state, with the state's hint. */
export function repositoryNotLoaded(w: Words, state: string, retry: () => void): ElementNode {
  return notLoadedPage(w, "missing.repository", retry, w.maybe(`hint.${state}`, ""));
}

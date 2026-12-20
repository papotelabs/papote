// How a plugin's views tell failures in its own words (plugin authoring guide › Failures and starts
// go through toasts). The toolkit's tellers (@papote/plugin/view: `fail`, `notLoaded`,
// `notLoadedPage`, `ReadTeller`) take texts and a Retry already worded; a plugin has words by key.
// `wordedTellers` binds the two once, in the plugin's views/failures.ts, so no plugin copies the
// wrappers:
//
//   export const { again, tell, notLoaded, notLoadedPage } = wordedTellers<Key>("retry");

import { fail, notLoaded, notLoadedPage, type ElementNode, type NotLoadedPageOptions, type RetryAction } from "@papote/plugin/view";

/** A plugin's words, as far as the tellers read them: the text of a key. */
export interface Worded<K extends string> {
  t(key: K): string;
}

/** The tellers of one plugin, each taking the plugin's words first. */
export interface WordedTellers<K extends string> {
  /** Trying again: Retry in the person's language, and what it runs (what `ReadTeller.end` takes). */
  again(w: Worded<K>, run: () => void): RetryAction;
  /** Tells a failure in a toast: `id` is the failure's own, so told again it replaces its toast; `retry` adds the Retry button. */
  tell(w: Worded<K>, id: string, text: string, retry?: () => void): void;
  /** A place in a pane or a panel that could not load: `what` is missing, in the muted colour, and Retry. */
  notLoaded(w: Worded<K>, what: K, retry: () => void): ElementNode;
  /** A page or a whole view that could not load: the empty state titled `what`, with Retry; `options`: a hint, more ways out. */
  notLoadedPage(w: Worded<K>, what: K, retry: () => void, options?: NotLoadedPageOptions): ElementNode;
}

/** The tellers of a plugin whose Retry label is the text of `retryKey`. */
export function wordedTellers<K extends string>(retryKey: K): WordedTellers<K> {
  const again = (w: Worded<K>, run: () => void): RetryAction => ({ label: w.t(retryKey), run });
  return {
    again,
    tell(w, id, text, retry) {
      fail(text, retry === undefined ? { id } : { id, action: again(w, retry) });
    },
    notLoaded: (w, what, retry) => notLoaded(w.t(what), again(w, retry)),
    notLoadedPage: (w, what, retry, options) => notLoadedPage(w.t(what), again(w, retry), options),
  };
}

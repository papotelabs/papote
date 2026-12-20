// What one key-based provider plugin (Mistral, Mammouth, OpenAI) says of itself to the views it
// shares with the others: who it is, where its key is typed and made, the page of the provider's
// own its tab links to, and the words that are its own.

import type { Key } from "./strings.ts";

/** The words every plugin gives (its tab's last section), and any it says in its own way. */
export type OwnWords = Pick<Record<Key, string>, "outsideHeading" | "outsideText" | "outsideLink"> & Partial<Record<Key, string>>;

/** One key-based provider plugin, as its `views/plugin.ts` describes it. */
export interface KeyedProvider {
  /** The plugin's id, which is also the provider's and its tab's (`mistral`). */
  id: string;
  /** The provider's name, as the words say it (`Mistral`): `{provider}` in the shared words. */
  name: string;
  /** The icon of the tab's header: the manifest's. */
  icon: string;
  /** The environment variable the provider reads first, until an answer names it. */
  keyVariable: string;
  /** The page of the provider's own that the tab's last section links to (its status page, its docs), opened outside: a plain link, no frame. */
  outside: string;
  /** Where an account makes its API keys, opened outside. Without it the views name no such place. */
  account?: string;
  /** The models take the tab's whole width and the last section sits beside the tiers: for a long list. */
  wideModels?: boolean;
  /** Its own words, over the shared ones. */
  words: OwnWords;
}

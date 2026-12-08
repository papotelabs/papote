// The camera's words, by key (wiki: UI component guidelines › Text: i18n), through the SDK's
// `catalogue`: English only until Papote gives plugins catalogues, a locale without its own words
// falling back to `en`. The capture's own labels (the veil, the tools, OK, the errors' messages)
// are the shell's, not these.

import { catalogue, type Words } from "@papote/plugin/view";

const EN = {
  camera: "Screenshot",
  captureFailed: "The screenshot failed.",
};

export type Strings = Words<keyof typeof EN>;

/** The words for `locale` (`fr-CA`, then `fr`, then `en`). */
export const strings: (locale: string) => Strings = catalogue(EN);

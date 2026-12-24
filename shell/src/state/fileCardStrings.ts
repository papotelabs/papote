// The words of the `file` card (`papote.show_file`): the files an agent shows the person. English
// catalogue in the pattern of fileStrings.ts (the shell has no i18n layer yet).

import { catalogue } from "./catalog";

const EN = {
  /** The card's accessible name (one file, then several). */
  "card.one": "File shown by the agent: {name}",
  "card.many": "{count} files shown by the agent",
  /** The badge in the card's head. */
  "card.badge": "file · Papote",
  /** The list of file chips. */
  "list": "Files",
  /** An image's alt text and its larger view's title. */
  "image.alt": "{name}",
  /** An image still being fetched. */
  "image.loading": "{name}: loading",
  /** An image the server no longer has, or that could not be fetched now. */
  "image.gone": "{name}: no longer available",
  "image.failed": "{name}: could not be loaded",
  /** A chip's button: saves the file. */
  "chip.save": "Save {name}",
  "chip.saving": "Saving {name}…",
  "chip.failed": "{name} could not be saved: {error}",
  /** A chip's size and type, as read aloud. */
  "chip.detail": "{type}, {size}",
} as const;

export type FileCardStringKey = keyof typeof EN;

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export const fcs = catalogue(EN).t;

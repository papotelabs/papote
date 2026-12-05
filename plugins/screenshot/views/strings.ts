// The camera's words, by key (wiki: UI component guidelines › Text: i18n). English only until
// Papote gives plugins catalogues: a locale without its own falls back to `en`. The capture's
// own labels (the veil, the tools, OK, the errors' messages) are the shell's, not these.

const EN = {
  camera: "Screenshot",
  captureFailed: "The screenshot failed.",
};

export type Strings = typeof EN;

const CATALOGUES: Record<string, Strings> = { en: EN };

/** The words for `locale` (`fr-CA`, then `fr`, then `en`). */
export function strings(locale: string): Strings {
  const tag = locale.toLowerCase();
  return CATALOGUES[tag] ?? CATALOGUES[tag.split("-")[0] ?? ""] ?? EN;
}

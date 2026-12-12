// Catalogues of words by key with named placeholders (wiki: UI component guidelines › Text: i18n):
// the SDK's. Each part of the tab (the frame, each page) keeps its own catalogue and makes its words
// with `catalogue(EN)`, so a page's strings live in the page's own files. English only until Papote
// gives plugins catalogues: a locale without its own falls back to English; numbers in placeholders
// and plural forms follow the view's locale.

export { catalogue, supported, type PluralBase, type Vars, type Words } from "@papote/plugin/view";

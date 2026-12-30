// The screencast reader's words (Screencast.tsx), by key: the shell has no i18n layer yet (wiki:
// UI component guidelines, "What exists"), so this is their English catalogue.

const EN = {
  "picture": "The page, as the browser shows it",
  "scroller": "The page's picture: scroll down for the rest of it",
  "starting": "Starting the page's picture…",
  "disconnected": "Not connected to Papote's backend: the page's picture comes back once it is.",
  "closed": "The page is not open. Its picture comes back when it opens.",
  "refused": "The page's picture could not be shown.",
  "retry": "Try again",
  "roledescription": "web page",
  "hint": "Keys and the pointer go to the page. Press F6 to leave it, Shift+F6 to go back.",
} as const;

export type ScreencastStringKey = keyof typeof EN;

export function st(key: ScreencastStringKey): string {
  return EN[key];
}

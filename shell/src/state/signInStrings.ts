// The words of the browser sign-in screen (ui/SignIn.tsx, state/signIn.ts) and of Sign out. English
// catalogue in the pattern of externalStrings.ts (the shell has no i18n layer yet).

import { catalogue } from "./catalog";

const EN = {
  "title": "Sign in to Papote",
  "lead": "Enter this backend's access key.",
  "key.label": "Access key",
  "button": "Sign in",
  "button.busy": "Signing in…",
  "error.wrong": "That access key was not accepted. Check it and try again.",
  "error.empty": "Enter the access key first.",
  "error.shape": "An access key is 32 to 128 hexadecimal characters (0-9 and a-f). Check what you pasted.",
  "error.tooMany": "Too many attempts. Try again later.",
  "error.unreachable": "The backend could not be reached. Check your connection and try again.",
  "error.unexpected": "The backend answered something unexpected. Try again later.",
  "signOut": "Sign out",
  "signOut.hint": "Ends this browser's session on the backend.",
  "expired": "Your session ended. Sign in again.",
} as const;

export type SignInStringKey = keyof typeof EN;

/** The text of `key`. */
export const sit = catalogue(EN).t;

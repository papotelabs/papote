// The words of the browser sign-in screen (ui/SignIn.tsx, state/signIn.ts) and of Sign out. English
// catalogue in the pattern of externalStrings.ts (the shell has no i18n layer yet).

import { catalogue } from "./catalog";

const EN = {
  "title": "Sign in to Papote",
  "lead": "Enter this backend's access key. It is a long random key: let your password manager save and fill it.",
  "key.label": "Access key",
  "button": "Sign in",
  "button.busy": "Signing in…",
  "error.wrong": "That access key was not accepted. Check it and try again.",
  "error.empty": "Enter the access key first.",
  "error.shape": "An access key is 32 to 128 hexadecimal characters (0-9 and a-f). Check what you pasted.",
  "error.tooMany": "Too many attempts. Try again later.",
  "error.tooMany.wait": "Too many attempts. Try again in {seconds} s.",
  "error.unreachable": "The backend could not be reached. Check your connection and try again.",
  "error.unexpected": "The backend answered something unexpected. Try again later.",
  "signOut": "Sign out",
  "signOut.hint": "Ends this browser tab's session on the backend. Closing the tab does not sign out: the browser's \"reopen closed tab\" can bring the session back until it expires.",
  "signOut.notReached": "Signed out here. The server could not be reached, so this tab's session ends there by itself within 12 hours.",
  "signOutEverywhere": "Sign out everywhere",
  "signOutEverywhere.hint": "Ends every session of this backend, in every browser, and signs this tab out.",
  "everywhere.notReached": "Signed out here. The server could not be reached, so the other sessions end by themselves within 12 hours.",
  "expired": "Your session ended. Sign in again.",
} as const;

export type SignInStringKey = keyof typeof EN;

/** The text of `key`. */
export const sit = catalogue(EN).t;

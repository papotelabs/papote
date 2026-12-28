// The reasons the shell has no backend to reach (api/launch.ts): what the banner and the log say
// when the address or the credential is refused. English catalogue in the pattern of
// connectionStrings.ts. None of them names a token.

import { catalogue } from "../state/catalog";

const EN = {
  "address.missing": "The backend's address is missing or too long.",
  "address.scheme": "The backend's address must start with wss:// (or ws:// for this machine).",
  "address.invalid": "The backend's address is not a valid address.",
  "address.user": "The backend's address must not carry a user or password.",
  "address.noHost": "The backend's address has no host.",
  "address.path": "The backend's address must be a host and a port only.",
  "address.clearText": "Refused: ws:// to a host that is not this machine sends the key in clear. Use wss://.",
  "address.unread": "The backend's address could not be read.",
  "app.noLaunch": "The app gave no valid address and token.",
  "app.noSeam": "This version of the app cannot change the remote backend from here. Update Papote.",
  "browser.signIn": "Sign in to continue.",
  "browser.notHttps": "Refused: this page is not served over https, so the sign-in would cross the network in clear.",
  "none.dev": "No backend: start the shell with `pnpm dev`, which starts papote-server first.",
  "none.app": "No backend: the shell runs inside the Papote app.",
} as const;

export type LaunchStringKey = keyof typeof EN;

/** The text of `key`. */
export const lnt = catalogue(EN).t;

// The words of Settings › General › Remote backend (ui/settings/RemoteBackend.tsx,
// state/remoteBackend.ts). English catalogue in the pattern of signInStrings.ts.

import { catalogue } from "./catalog";

const EN = {
  title: "Remote backend",
  intro: "Use a Papote server on another machine instead of this app's own. The access key is kept in the system keychain.",
  loading: "Reading the setting…",
  "loadFailed": "Could not read this setting: {message}",
  retry: "Try again",
  "now.local": "Connected to: this app's own backend (local).",
  "now.remote": "Connected to: {address}",
  "now.env": "Connected to {address}, set by the environment (PAPOTE_REMOTE_URL). It cannot be changed here.",
  "now.broken": "A remote backend is set but cannot be used, so no backend is running.",
  "problem": "Problem: {message}",
  "saved": "Saved: {address}",
  "address.label": "Server address",
  "address.placeholder": "https://papote.example.com",
  "key.label": "Access key",
  "key.placeholder": "Paste the access key",
  "key.saved": "Saved (leave empty to keep it)",
  "hint": "https:// only, with the host and an optional port. The key is 32 to 128 lowercase hexadecimal characters.",
  save: "Save",
  saving: "Saving…",
  useLocal: "Use local backend",
  done: "Saved.",
  cleared: "The local backend will be used.",
  "restart.notice": "The change applies when Papote restarts.",
  "restart.button": "Restart now",
  "restart.busy": "Restarting…",
  "error.address.empty": "Enter the server address.",
  "error.address.chars": "The address has spaces or characters outside ASCII (write an international name in its xn-- form).",
  "error.address.scheme": "The address must start with https:// (the access key must not cross the network in clear).",
  "error.address.user": "The address must not carry a user or password.",
  "error.address.path": "The address must be a host and an optional port only, with no path, query or fragment.",
  "error.address.host": "The address has no valid host name.",
  "error.address.ipv6": "An IPv6 address is not accepted: use the server's host name.",
  "error.address.port": "The port must be a number from 1 to 65535.",
  "error.key.required": "Enter the access key.",
  "error.key.shape": "The access key must be 32 to 128 lowercase hexadecimal characters.",
  "error.unknown": "The app refused the change.",
  "error.restart": "The app could not restart. Close it and open it again.",
} as const;

export type RemoteBackendKey = keyof typeof EN;

/** The text of `key`, with `{name}` put in from `values`. */
export const rbt = catalogue(EN).t;

// Phone connect's words, for its tab and its Dashboard panel, by key with named placeholders (wiki:
// UI component guidelines › 1. Text: i18n). English only until Papote gives plugins catalogues: a
// locale without its own falls back to `en`.

import { catalogue, type Words } from "@papote/plugin/view";

const EN = {
  title: "Phone connect",
  reading: "Reading the phone access…",
  notLoaded: "Phone access not loaded",
  readFailed: "Could not read the phone access: {reason}",
  unreadable: "the server answered something else",
  retry: "Retry",
  unavailable: "Phone access is not available",
  unavailableNoReason: "This server cannot offer phone access.",
  openSettings: "Open Settings › Experimental › Remote backend",
  flagHint: "Turn on Remote backend in Settings › Experimental, then come back.",
  introLan: "Scan the code with your phone's camera to open Papote there, already signed in. The phone must be on the same network as this computer.",
  introRemote: "Scan the code with your phone's camera to open this backend's Papote there, already signed in.",
  switchLabel: "Let a phone on this network connect",
  turnedOn: "Phone access is on.",
  turnedOff: "Phone access is off.",
  changeFailed: "Could not change the phone access: {reason}",
  keyWarningTitle: "The code holds your access key",
  keyWarning: "Anyone who photographs or copies it gets into Papote as you. Show it only to your phone, and turn the access off when you are done.",
  qrLabel: "QR code that opens Papote on a phone, signed in",
  address: "Address",
  addresses: "Reachable at",
  fingerprint: "Certificate fingerprint (SHA-256)",
  certTitle: "Expect a certificate warning, once",
  certNote: "The phone will warn that the connection is not private: this computer makes its own certificate. Compare the fingerprint above with the one the phone shows, then continue.",
  noCode: "The server gave no address yet.",
  panelOff: "Phone access is off.",
  panelOpen: "Open Phone connect",
  panelAddress: "{address}",
} as const;

export type Key = keyof typeof EN;

/** The words and formats of one locale. */
export type Strings = Words<Key>;

/** Phone connect's words in a locale. */
export const strings = catalogue(EN);

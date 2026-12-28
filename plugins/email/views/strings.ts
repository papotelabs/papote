// The Email plugin's words, by key with named placeholders (wiki: UI component guidelines › 1.
// Text: i18n). English only until Papote gives plugins catalogues: a locale without its own falls
// back to `en`. A sentence that holds a link is one string, the link a placeholder `rich` fills.

import { fillerFor, richText, supported, type Child, type RichPart } from "@papote/plugin/view";

const EN = {
  title: "Email",
  intro: "Lets agents read your mail from Gmail, Outlook and Microsoft 365, and IMAP servers. It never sends, drafts, moves, deletes or flags a message.",
  refresh: "Refresh",
  actions: "Email actions",
  moreActions: "More actions",
  retry: "Retry",
  reading: "Reading the mailboxes…",
  readFailed: "Could not read the mailboxes: {reason}",
  backendOther: "the plugin's backend answered something else",
  notLoaded: "Mailboxes not loaded",
  mailboxesHeading: "Mailboxes",
  colMailbox: "Mailbox",
  colProvider: "Provider",
  colAccount: "Account",
  colState: "State",
  "provider.google": "Gmail",
  "provider.microsoft": "Microsoft",
  "provider.imap": "IMAP",
  "state.ready": "Ready",
  "state.needsSignIn": "Sign in again",
  "state.missingScopes": "Reconnect for mail",
  "state.expiresSoon": "Expires soon",
  "state.connecting": "Connecting",
  "state.missing": "Signed out",
  "state.imap": "Password in the secret store",
  emptyTitle: "No mailbox connected",
  emptyText: "Add a mail server in the Email plugin's settings: Gmail with an app password, or any IMAP server.",
  addServer: "Add a mail server",
  accountsLink: "Connect a Google or Microsoft account instead",
  accountsOffLink: "Turn on connected accounts to use a Google or Microsoft account",
  manage: "Add or change mail servers in {settings}.",
  settingsLink: "the Email plugin's settings",
  gmailHeading: "Gmail with an app password",
  gmailSteps: "Turn on {twoStep}, create an app password at {appPasswords}, then pick Gmail as the server's provider in the settings and paste it.",
  twoStepLink: "2-Step Verification",
  appPasswordsLink: "myaccount.google.com/apppasswords",
  readOnly: "Folders are opened read only: nothing is marked read, and attachments are listed, never opened.",
} as const;

export type Key = keyof typeof EN;

const CATALOGUES: Record<string, Partial<Record<Key, string>>> = { en: EN };

export interface Strings {
  t(key: Key, vars?: Record<string, string | number>): string;
  rich(key: Key, parts: Readonly<Record<string, RichPart>>): Child[];
  /** A word of a family by its value, or the value itself when the family has none. */
  word(family: "provider" | "state", value: string): string;
}

export function strings(locale: string): Strings {
  const loc = supported(locale);
  const words: Record<Key, string> = { ...EN, ...CATALOGUES[loc.split("-")[0] ?? "en"] };
  const fill = fillerFor(loc);
  return {
    t: (key, vars) => fill(words[key], vars),
    rich: (key, parts) => richText(words[key], parts),
    word: (family, value) => {
      const key = `${family}.${value}`;
      return Object.hasOwn(words, key) ? words[key as Key] : value;
    },
  };
}

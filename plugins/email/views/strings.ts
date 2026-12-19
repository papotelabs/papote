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
  reading: "Reading…",
  failed: "Could not read the mailboxes: {reason}",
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
  accountsOff: "Gmail through Google's API and Microsoft need connected accounts, an experimental feature that is off. Turn it on in {experimental}. Gmail with an app password does not need it.",
  emptyTitle: "No mailbox yet",
  emptyText: "Read Gmail with an app password, connect a Google or Microsoft account, or set an IMAP server, as below.",
  gmailHeading: "Read Gmail",
  gmailIntro: "The easy way to read Gmail: an app password, no Google Cloud app.",
  gmailStep1: "1. Turn on {twoStep} on your Google account.",
  gmailStep2: "2. Create an app password at {appPasswords}.",
  gmailStep3: "3. In {settings}, pick Gmail as an IMAP server's provider, type your Gmail address and paste the app password.",
  twoStepLink: "2-Step Verification",
  appPasswordsLink: "myaccount.google.com/apppasswords",
  connectHeading: "Connect a mailbox",
  connectAccounts: "Gmail through Google's API, Outlook and Microsoft 365: connect the account in {accounts}. The first time an agent reads it, Papote asks you on a card to let this plugin read that account's mail (read only).",
  connectFlag: "Connected accounts are experimental: turn them on in {experimental} first.",
  connectImap: "Any other mail server: set its host, user name and password in {settings}. Papote connects over TLS on port 993 and asks you on a card before the plugin reaches a new server.",
  accountsLink: "Settings › Security › Connected accounts",
  experimentalLink: "Settings › Experimental",
  settingsLink: "the Email plugin's settings",
  readOnly: "Read only: folders are opened read only and nothing is marked read. Attachments are listed by name and size; their content is never read.",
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

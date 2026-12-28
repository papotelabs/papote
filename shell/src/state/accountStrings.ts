// The words of Settings › Security › Connected accounts (design: Connected accounts › 7; mockup
// accounts/Connected accounts, Waiting for browser sign-in). The shell has no i18n layer yet (wiki:
// UI component guidelines, "Text: i18n"): this is the page's English catalogue, with named
// placeholders and the `.one`/`.other` forms read by `acxCount`.

import { catalogue } from "./catalog";

const EN = {
  "page.lead": "Sign in once, then choose which plugins may use each account. Tokens stay in Papote's encrypted store; plugins never see them.",
  "page.scopeTitle": "One list for this Papote; each plugin is allowed an account per workspace",
  "page.loading": "Loading the accounts…",
  "page.failed": "The accounts could not be listed: {error}",
  "page.retry": "Try again",
  "page.noProviders": "No provider is offered.",

  // The banner while the store is locked
  "locked.text": "The secret store is locked. Unlock it to connect accounts or let plugins use them.",
  "locked.unlock": "Unlock",

  // A provider's group
  "provider.connect": "Connect",
  "provider.connectLabel": "Connect a {provider} account",
  "provider.empty": "No {provider} account yet.",
  "provider.needsClient": "{provider} needs your own client before it can connect: enter it under Advanced below.",

  // The wait for the browser
  "wait.title": "Finish signing in through your browser",
  "wait.text": "Papote opened the {provider} sign-in page. Come back here when you are done.",
  "wait.elsewhere": "A {provider} sign-in is waiting for the browser.",
  "wait.again": "Open the page again",
  "wait.cancel": "Cancel",
  "wait.cancelLabel": "Cancel the {provider} sign-in",
  "wait.label": "Waiting for sign-in",
  "wait.starting": "Opening the sign-in page…",

  // How the last sign-in ended
  "end.failed": "The last sign-in did not finish: {words}",
  "end.missing": "Connected, but {provider} did not grant everything asked: {scopes}.",

  // An account's row
  "account.scopesNone": "Your name and email only",
  "account.usedBy": "Used by:",
  "account.usedNone": "No plugin uses this account.",
  "account.use": "{plugin} in {workspace}",
  "account.revoke": "Revoke",
  "account.revokeLabel": "Revoke {account} from {plugin} in {workspace}",
  "account.revoking": "Revoking…",
  "account.reconnect": "Reconnect",
  "account.reconnectLabel": "Reconnect {account}",
  "account.signOut": "Sign out",
  "account.signOutLabel": "Sign out of {account}",
  "account.missing": "Not granted yet: {scopes}",

  // The status badge
  "status.ready": "Connected",
  "status.expiresSoon": "Connected",
  "status.needsSignIn": "Sign in again",
  "status.missingScopes": "Needs more access",
  "status.connecting": "Connecting",
  "status.locked": "Store locked",

  // Sign out
  "signOut.title": "Sign out of {account}?",
  "signOut.grants": "Every plugin that uses it loses it, in every workspace.",
  "signOut.grantsNone": "No plugin uses it now.",
  "signOut.usedBy": "Used now by: {uses}.",
  "signOut.tokens": "Papote forgets its sign-in. You can connect it again later.",
  "signOut.revoke": "Also withdraw Papote's access at {provider}",
  "signOut.cancel": "Cancel",
  "signOut.confirm": "Sign out",
  "signOut.busy": "Signing out…",
  "signOut.done.one": "Signed out of {account}. {count} plugin lost it.",
  "signOut.done.other": "Signed out of {account}. {count} plugins lost it.",
  "signOut.doneNone": "Signed out of {account}.",
  "signOut.notRevoked": "Papote's access at {provider} was not withdrawn: {words}",

  // Advanced: the person's own client
  "client.summary": "Advanced: your own OAuth client",
  "client.set": "Your own client is set.",
  "client.id": "Client id",
  // Hints under the fields, not placeholders: a placeholder was cut where the field is narrow.
  "client.idHint": "From the provider's developer console.",
  "client.secret": "Client secret",
  "client.secretHint": "Kept in the secret store.",
  "client.secretSavedHint": "Saved. Leave empty to keep it.",
  "client.save": "Save",
  "client.saving": "Saving…",
  "client.remove": "Remove",
  "client.removeLabel": "Remove your own {provider} client",
  "client.saved": "Saved.",
  "client.removed": "Removed.",
  "client.idEmpty": "Enter the client id.",

  // Errors
  "error.needsOwnClient": "{provider} needs your own client first: enter it under Advanced.",
  "error.locked": "The secret store is locked. Unlock it, then try again.",
  "error.unknownAccount": "This account is no longer connected.",
  "error.unknownWorkspace": "That workspace no longer exists.",
  "error.off": "Connected accounts were turned off in Experimental.",
  "error.refused": "The sign-in address was refused: Papote opens only https addresses.",
  "error.openFailed": "The browser could not be opened. Try again.",
} as const;

const words = catalogue(EN);

/** The English of `key`, its placeholders filled from `values`. */
export const acx = words.t;
/** The plural form of `base` for `count`. */
export const acxCount = words.count;

// How the Email tab tells a failure (plugin authoring guide › Failures and starts go through
// toasts): never as text in its layout. The mailboxes not read are a danger toast with the
// backend's own words and Retry (the toolkit's `ReadTeller`); when nothing was read before, their
// place says "Mailboxes not loaded", in the muted colour, with Retry (`notLoadedPage`). A failed
// Refresh keeps the mailboxes shown. No mailbox at all is a state, not a failure: email.ts draws it.

import { wordedTellers } from "@papote/plugin-common/failures";
import type { Key } from "./strings.ts";

/** The toast of a failed read: told again, it replaces its toast. */
export const TOAST_MAILBOXES = "email-mailboxes";

/** The tellers in the Email plugin's words: `again` is Retry as a `ReadTeller` takes it. */
export const { again, notLoadedPage } = wordedTellers<Key>("retry");

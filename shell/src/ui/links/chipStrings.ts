// The words a link chip adds around its link (LinkChip.tsx), by key: the shell has no i18n layer
// yet (wiki: UI guidelines › Text and i18n); catalog.ts fills them. The link itself, its label and
// its owner's title and message are data, shown as they come.

import type { LinkErrorCode } from "@bindings/LinkErrorCode";
import { catalogue } from "../../state/catalog";

const EN = {
  /** A chip drawn outside any workspace: its tooltip. */
  "noWorkspace.title": "Opens in a workspace. {link}",
  /** A failed chip's tooltip: the owner's words (else `failed.message`), then the link. */
  "failed.title": "{message} {link}",
  "failed.message": "This link cannot be opened.",
  /** After a failed chip's words, for a screen reader: the dashed look and the mark say it to the eye. */
  "failed.said": " (cannot be opened: {reason})",
  "noOwner.said": " (no plugin here opens it)",
  /** Why, when the owner gave no words. */
  "reason.not-found": "not found",
  "reason.forbidden": "not allowed",
  "reason.invalid": "not a valid link",
  "reason.unavailable": "not available now",
  "reason.no-owner": "no plugin here opens it",
} as const;

export const chipWords = catalogue<keyof typeof EN>(EN);

/** Why a link failed, in words: its owner's, else the code's own. */
export function failureReason(error: LinkErrorCode, message: string | undefined): string {
  return message ?? chipWords.t(`reason.${error}`);
}

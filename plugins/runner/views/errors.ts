// Why a call to the backend failed, in the person's words when the refusal carries a reason the
// tab knows (`data.reason`: `needs-ok`, `changed`, `unknown`, `unreadable`, `exists`), else the
// backend's message (`invalid` says which field or line).

import { CallError, errorMessage } from "@papote/plugin/view";
import type { Key, Strings } from "./strings.ts";

/** The message of a caught value (the SDK's `errorMessage`). */
export const message = errorMessage;

/** The backend's `data.reason` of a refusal the tab acts on, if the error carries one. */
export function reasonOf(e: unknown): string | null {
  const reason = e instanceof CallError ? e.data?.reason : undefined;
  return typeof reason === "string" ? reason : null;
}

const REASON_WORDS: Record<string, Key> = {
  "needs-ok": "reason.needsOk",
  changed: "reason.changed",
  unknown: "reason.unknown",
  unreadable: "reason.unreadable",
  exists: "reason.exists",
};

/** Why `e` happened, for the person. */
export function why(e: unknown, w: Strings): string {
  const reason = reasonOf(e);
  const key = reason === null ? undefined : REASON_WORDS[reason];
  return key ? w.t(key) : message(e);
}

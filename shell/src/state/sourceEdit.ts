// The rules of Edit… on a saved source (wiki: Updates and distribution › Sources and the remote
// catalogue, row 203 D16, build step 5b; mockup settings-marketplace's `#se-acme`, `#se-opr`,
// `#se-oct`, `#se-mine`): who has one, which badge is locked, what a Save sends and where the
// server's refusal is shown. Pure, so the rules are tested without a page.
//
// The reserved names and badges are not in the bindings: the server refuses them
// (`name-reserved`) and the dialog shows its refusal under the field. Length, emptiness and
// control characters are checked here as the server does, so Save is off before a round trip.

import type { SourceRefusal } from "@bindings/SourceRefusal";
import type { SourceView } from "@bindings/SourceView";
import { sx } from "./sourceStrings";

/** The badge the Papote catalogue's root grants, to any source whose root it is (D13). */
export const PAPOTE_BADGE = "Papote";
/** The longest name, in characters (the server's `MAX_NAME_CHARS`). */
export const MAX_SOURCE_NAME = 60;
/** The longest badge, in characters (the server's `MAX_BADGE_CHARS`): it is drawn on every card. */
export const MAX_SOURCE_BADGE = 30;

/** Why the badge field is not drawn: its root grants "Papote", or a local folder shows "local". */
export type BadgeLock = "papote" | "local" | null;

/** The fields of `plugin.sourceUpdate` the dialog sends; an absent one is kept. */
export interface SourceEdit {
  name?: string;
  badge?: string | null;
}

/** A field of the dialog. */
export type EditField = "name" | "badge";

/** Where a refusal goes: under a field, at the foot of the form, or to the badge's confirmation. */
export type Placed =
  | { at: EditField | "form"; text: string }
  | { at: "confirm"; badge: string };

/** Whether a row has Edit…: not the Papote catalogue, nor a row the command line added. */
export function canEdit(view: SourceView): boolean {
  return !view.builtIn && !view.derived;
}

/**
 * The badge `view` cannot change: a local folder's plugins always show "local" (decided
 * 2026-11-25); a source whose root is the catalogue's shows "Papote" (D13). Its root is the
 * catalogue's when the fingerprints match, or when it already shows "Papote", which no source
 * can take by name.
 */
export function badgeLock(view: SourceView, sources: readonly SourceView[]): BadgeLock {
  if (view.kind === "local-folder") return "local";
  if (view.badge === PAPOTE_BADGE) return "papote";
  const root = sources.find((s) => s.builtIn)?.rootFingerprint ?? null;
  return root !== null && view.rootFingerprint === root ? "papote" : null;
}

/** What is wrong with `text` as a name or badge of at most `max` characters, once trimmed. */
export function labelProblem(text: string, max: number): string | null {
  const label = text.trim();
  if (label.length === 0) return sx("edit.empty");
  // Counted in code points, as the server counts characters.
  if (Array.from(label).length > max) return sx("edit.tooLong", { max });
  // eslint-disable-next-line no-control-regex -- control characters are what this looks for
  if (/[\u0000-\u001f\u007f-\u009f]/.test(label)) return sx("edit.control");
  return null;
}

/** What is wrong with the badge field: nothing when empty, which means none. */
export function badgeProblem(text: string): string | null {
  return text.trim() === "" ? null : labelProblem(text, MAX_SOURCE_BADGE);
}

/**
 * What Save sends: the fields that changed, trimmed; an empty badge is `null` (none). A locked
 * badge is never sent.
 */
export function editOf(view: SourceView, name: string, badge: string, lock: BadgeLock): SourceEdit {
  const edit: SourceEdit = {};
  const newName = name.trim();
  if (newName !== view.name) edit.name = newName;
  if (lock === null) {
    const newBadge = badge.trim() === "" ? null : badge.trim();
    if (newBadge !== view.badge) edit.badge = newBadge;
  }
  return edit;
}

/** Whether `edit` changes nothing. */
export function isNoChange(edit: SourceEdit): boolean {
  return edit.name === undefined && edit.badge === undefined;
}

/** The one field `sent` carries, or "form" when it carries both (or neither). */
function onlyFieldSent(sent: SourceEdit): EditField | "form" {
  if (sent.name !== undefined && sent.badge === undefined) return "name";
  if (sent.badge !== undefined && sent.name === undefined) return "badge";
  return "form";
}

/** The field of `sent` whose value a refusal names, else `fallback`. */
function fieldNamed(named: string, sent: SourceEdit, fallback: EditField | "form"): EditField | "form" {
  if (named === sent.name) return "name";
  return named === sent.badge ? "badge" : fallback;
}

/**
 * Where a refusal of `sent` is shown. `badge-needs-confirmation` opens the confirmation, which
 * the server asks for last, once the name and badge passed. A refusal that does not say which
 * field it is about goes under the one sent, or at the foot when both were; `other` is the
 * row's words for the rest (sourceErrorText).
 */
export function placeRefusal(refusal: SourceRefusal, sent: SourceEdit, other: string): Placed {
  const only = onlyFieldSent(sent);
  switch (refusal.reason) {
    case "badge-needs-confirmation":
      return { at: "confirm", badge: refusal.badge };
    case "name-reserved": {
      const at = fieldNamed(refusal.name, sent, only);
      return { at, text: sx("edit.reserved", { name: refusal.name }) };
    }
    case "bad-name":
      return { at: only, text: refusal.message };
    case "badge-not-allowed":
      return { at: "badge", text: other };
    default:
      return { at: "form", text: other };
  }
}

/**
 * A fingerprint shortened to its first `head` groups and its last: "7c1e 0a42 … a90d" (the
 * source rows), "4f9a 33c1 d7e0 … c21e" (an install's Details, `head` 3).
 */
export function elidedFingerprint(fingerprint: string, head = 2): string {
  const groups = fingerprint.split(/\s+/).filter((g) => g !== "" && g !== "…");
  if (groups.length <= head + 1) return groups.join(" ");
  return `${groups.slice(0, head).join(" ")} … ${groups.at(-1) ?? ""}`;
}

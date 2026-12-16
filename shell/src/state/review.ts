// The pure part of a prepared conversation's review (ui/dock/ReviewSetup.tsx): which working places
// its Works in select offers, and its tags as the server will keep them. Pure, so
// test/reviewPanel.test.ts checks them without a DOM.

import type { WorkPlace as WirePlace } from "@bindings/WorkPlace";
import type { WorkPlace } from "./sharedFolder";

/** At most this many tags, each at most `TAG_MAX_LENGTH` characters (the server's `person_tags`). */
export const TAGS_MAX = 12;
export const TAG_MAX_LENGTH = 32;

/** The place `conversation.setWorkPlace` takes for where it works now: its own folder, made or not, is `own`. */
export function wirePlace(place: WorkPlace): WirePlace {
  switch (place.kind) {
    case "own":
    case "own-pending":
      return "own";
    case "shared":
      return "shared";
    case "workspace":
      return "workspace";
  }
}

/**
 * The places the review offers, in order: the workspace folder always; its own folder when a
 * plugin of the workspace makes one (`own`); the preparer's folder when the preparer has one
 * (`shared`); and, whatever these say, the place it has now, so the select never shows a value
 * it does not list.
 */
export function placesOffered(now: WirePlace, can: { own: boolean; shared: boolean }): WirePlace[] {
  const all: WirePlace[] = ["workspace", "own", "shared"];
  return all.filter((p) => p === now || p === "workspace" || (p === "own" && can.own) || (p === "shared" && can.shared));
}

/**
 * The tags as the server keeps them (`normalize_tag`): trimmed, lower case, each run of spaces one
 * `-`; blanks and repeats dropped. The tag field holds no more than `TAGS_MAX`: the server refuses more.
 */
export function normalTags(tags: readonly string[]): string[] {
  const out: string[] = [];
  for (const tag of tags) {
    const t = tag.trim().split(/\s+/).join("-").toLowerCase();
    if (t !== "" && !out.includes(t)) out.push(t);
  }
  return out;
}

// The words of the Granted and Blocked lists (wiki: Permissions and approval levels › 8, A plugin's
// page › What it may touch): where a granted item came from, and the line under the lists. Pure;
// the sentences are in permissionStrings.ts.

import type { GrantOrigin } from "@bindings/GrantOrigin";
import { pw } from "./permissionStrings";

/** Where a granted item came from: the manifest, you, or an approval level in a conversation. */
export function originWords(origin: GrantOrigin | undefined, levelName: (id: string) => string): string {
  if (origin === undefined || origin.by === "requested") return pw("origin.requested");
  if (origin.by === "person") return pw("origin.person");
  const level = levelName(origin.level);
  return pw(origin.conversation === undefined ? "origin.level" : "origin.levelInConversation", { level });
}

/** Papote's own items have no origin to tell: they are the person's, or a card's. */
export const PAPOTE_ORIGIN = pw("origin.papote");

/** The line under the two lists of a plugin: what happens to anything they do not cover. */
export const ANYTHING_ELSE = pw("lists.anythingElse");

/** The line under the lists of Papote's own permissions. */
export const PAPOTE_ANYTHING_ELSE = pw("lists.papoteAnythingElse");

// A conversation that works in a folder it does not own: one an agent prepared in its caller's
// folder (`papote.call_agent`, mode `new`, `workingFolder: "caller"`), or one a plugin proposed in a
// folder. The core's rule (`Conversation::owns_working_folder`): it has a `workingFolder` and
// `ownWorkingFolder` is not true. Only the folder's owner ends it with an end action (merge, push,
// discard): the server refuses the others, so the shell does not offer them and says whose the
// folder is. Pure, so test/sharedFolder.test.ts runs without a DOM.

import type { Conversation } from "@bindings/Conversation";
import type { WorkingFolder } from "@bindings/WorkingFolder";
import { cvt } from "./conversationStrings";

type Foldered = Pick<Conversation, "workingFolder" | "ownWorkingFolder">;

/** Whether the folder it works in was made for another conversation. False without a folder. */
export function sharesFolder(conversation: Foldered): boolean {
  return conversation.workingFolder !== undefined && conversation.ownWorkingFolder !== true;
}

/**
 * Whether a conversation of the workspace owns the folder: the core sets `preparedBy.sharedFolder`
 * only then. A folder a plugin proposed (`conversation.propose`) has no owner, nor does one a
 * conversation prepared there shares.
 */
function ownedByAnother(conversation: Pick<Conversation, "preparedBy">): boolean {
  return conversation.preparedBy?.sharedFolder === true;
}

/** Whose the folder is, in a line; null for a conversation that owns its folder or has none. */
export function sharedFolderNote(conversation: Foldered & Pick<Conversation, "preparedBy">): string | null {
  if (!sharesFolder(conversation)) return null;
  return cvt(ownedByAnother(conversation) ? "sharedFolder.note" : "sharedFolder.noteOther");
}

/** The same under a menu's End conversation, which keeps the folder: shorter, as an item's detail. */
export function sharedFolderEndDetail(conversation: Foldered & Pick<Conversation, "preparedBy">): string | null {
  if (!sharesFolder(conversation)) return null;
  return cvt(ownedByAnother(conversation) ? "sharedFolder.end" : "sharedFolder.endOther");
}

/**
 * Where a conversation works: a folder it shares, its own folder, its own folder not made yet (the
 * filler makes it before the first turn), or the workspace folder.
 */
export type WorkPlace =
  | { kind: "shared" | "own"; folder: WorkingFolder }
  | { kind: "own-pending" | "workspace" };

export function workPlace(conversation: Foldered): WorkPlace {
  const folder = conversation.workingFolder;
  if (folder !== undefined) return { kind: conversation.ownWorkingFolder === true ? "own" : "shared", folder };
  return { kind: conversation.ownWorkingFolder === true ? "own-pending" : "workspace" };
}

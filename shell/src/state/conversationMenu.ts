// What a conversation's menus offer, shared by the ⋯ menu of an open conversation and the
// right-click menu of the list's rows (wiki: App shell and workspace, The panel). The state items
// follow `conversation.setState`'s rule (wiki: Conversations and agents, Conversation states).

import type { Conversation } from "@bindings/Conversation";
import type { ConversationState } from "@bindings/ConversationState";
import type { EndAction } from "@bindings/EndAction";
import type { WorkingFolder } from "@bindings/WorkingFolder";
import { checkWorktree } from "./pluginAddress";
import { renameWhy } from "./conversationRename";
import { tagsWhy } from "./conversationTags";
import { learnWhy } from "./learnOffers";
import { sharedFolderEndDetail } from "./sharedFolder";

/** Where the menu opens: the panel's workspace (null on Home), and whether Home's full view shows. */
export interface MenuPlace {
  frame: string | null;
  full: boolean;
  /** The worktree the tabs show now (the address's `?wt`); null or absent: the main checkout. */
  worktree?: string | null;
}

/**
 * The worktree slug of a working folder: the whole workspace-relative path must be
 * `.papote/work/<slug>` (either slash; Files resolves `?wt` from the workspace root), the slug
 * checked as `?wt` is. Null for any other folder.
 */
export function worktreeSlugOf(folder: Pick<WorkingFolder, "path"> | undefined): string | null {
  if (folder === undefined) return null;
  const parts = folder.path.split(/[\\/]+/).filter((p) => p !== "" && p !== ".");
  const [first, second, slug] = parts;
  if (parts.length !== 3 || first !== ".papote" || second !== "work" || slug === undefined) return null;
  return checkWorktree(slug) ?? null;
}

/** "Switch to branch / worktree" (its worktree in the tabs), or "Back to main" when the tabs already show it. */
export interface WorktreeOffer {
  slug: string;
  /** The tabs already show this worktree: the item goes back to the main checkout. */
  shown: boolean;
}

/** A state the person sets from a menu, by the item's name. */
export type StateAction = "done" | "ended" | "reopen";

/** One state item: what it does and, when it cannot be chosen now, why (`null`: it can). */
export interface StateOffer {
  action: StateAction;
  /** The state `conversation.setState` is given. */
  to: Exclude<ConversationState, "working" | "needs-you" | "interrupted">;
  why: string | null;
  /**
   * Under an item that can be chosen, what it leaves as is: End conversation in a folder the
   * conversation does not own says the folder stays with its owner (state/sharedFolder.ts).
   */
  detail?: string;
}

export interface ConversationOffers {
  /** "Resume", first in the menu: only an interrupted conversation (its turn-failed card answers it). */
  resume: boolean;
  /** "Open in full view": on Home, outside the full view. */
  fullView: boolean;
  /** Points the tabs at its worktree (or back): only a conversation of a workspace with a worktree; null otherwise. */
  worktree: WorktreeOffer | null;
  /** "Move to a workspace…": only a conversation outside any workspace moves. */
  move: boolean;
  /** Mark done, Reopen, End conversation: those allowed from its state, in the menu's order. */
  states: StateOffer[];
  /** Why Rename… cannot be chosen now; `null`: it can (not while a turn runs or a card waits). */
  renameWhy: string | null;
  /** Why Edit tags… cannot be chosen now; `null`: it can (state/conversationTags.ts). */
  tagsWhy: string | null;
  /** Why Delete… cannot be chosen now; `null`: it can. */
  deleteWhy: string | null;
  /** Why Compact cannot be chosen now; `null`: it can (on the person's turn, with messages). */
  compactWhy: string | null;
  /** Why "Learn from this conversation" cannot be chosen now; `null`: it can (state/learn.ts). */
  learnWhy: string | null;
  /**
   * The end actions of its folder's filler (state/conversationEnd.ts), each opening the end
   * dialog: in place of End conversation, on the person's turn or once done. Empty otherwise.
   */
  ends: EndAction[];
}

/** What to do first, as every item disabled by a running turn or a waiting card says it. */
const STOP_FIRST = "stop it first";
const ANSWER_FIRST = "answer it first";

/** Why a conversation cannot be compacted now, `null` when it can: only on the person's turn. */
export function compactWhy(state: ConversationState, messageCount: number | undefined): string | null {
  switch (state) {
    case "working":
      return STOP_FIRST;
    case "needs-you":
    case "interrupted":
      return ANSWER_FIRST;
    case "ended":
      return "reopen it first";
    default:
      return messageCount === 0 ? "nothing to compact yet" : null;
  }
}

/**
 * The state items of each state. While a turn runs or waits on a card, only End shows, disabled
 * with what to do first: the person learns it exists without a row of greyed items.
 */
export function stateOffers(state: ConversationState): StateOffer[] {
  switch (state) {
    case "your-turn":
      return [{ action: "done", to: "done", why: null }, { action: "ended", to: "ended", why: null }];
    case "done":
      return [{ action: "reopen", to: "your-turn", why: null }, { action: "ended", to: "ended", why: null }];
    case "ended":
      return [{ action: "reopen", to: "your-turn", why: null }];
    case "working":
      return [{ action: "ended", to: "ended", why: STOP_FIRST }];
    case "needs-you":
    case "interrupted":
      return [{ action: "ended", to: "ended", why: ANSWER_FIRST }];
  }
}

/** Whether a conversation in `state` may end now through its folder's end actions. */
export function endsNow(state: ConversationState): boolean {
  return state === "your-turn" || state === "done";
}

/**
 * `ends`: the end actions of the conversation's folder filler (state/conversationEnd.ts's
 * `endActionsOf`). On the person's turn or once done they replace End conversation; while a turn
 * runs or a card waits, the one disabled End stays. A conversation that works in a folder it does
 * not own has no end actions (`endActionsOf` gives none): its End conversation says the folder stays.
 */
export function conversationOffers(
  conversation: Pick<Conversation, "workspace" | "state"> & Partial<Pick<Conversation, "messageCount" | "workingFolder" | "ownWorkingFolder" | "preparedBy" | "automation">>,
  place: MenuPlace,
  ends: readonly EndAction[] = [],
): ConversationOffers {
  const replaced = ends.length > 0 && endsNow(conversation.state);
  const kept = sharedFolderEndDetail(conversation);
  const states = stateOffers(conversation.state).map((s) => (kept !== null && s.action === "ended" && s.why === null ? { ...s, detail: kept } : s));
  return {
    resume: conversation.state === "interrupted",
    fullView: place.frame === null && !place.full,
    worktree: worktreeOffer(conversation, place),
    move: conversation.workspace === null,
    states: replaced ? states.filter((s) => s.action !== "ended") : states,
    ends: replaced ? [...ends] : [],
    renameWhy: renameWhy(conversation.state),
    tagsWhy: tagsWhy(conversation),
    // A waiting conversation can be deleted (its card goes with it); a running turn is stopped first.
    deleteWhy: conversation.state === "working" ? STOP_FIRST : null,
    compactWhy: compactWhy(conversation.state, conversation.messageCount),
    learnWhy: learnWhy(conversation),
  };
}

/** Whether a menu has an item that leads somewhere (full view, worktree, move), between Resume and what plugins lend or Rename…. */
export function leadsSomewhere(offers: Pick<ConversationOffers, "fullView" | "worktree" | "move">): boolean {
  return offers.fullView || offers.worktree !== null || offers.move;
}

/** The worktree item of a conversation: none outside a workspace or without a worktree folder. */
function worktreeOffer(conversation: Pick<Conversation, "workspace"> & Partial<Pick<Conversation, "workingFolder">>, place: MenuPlace): WorktreeOffer | null {
  const slug = conversation.workspace === null ? null : worktreeSlugOf(conversation.workingFolder);
  // Shown only on the conversation's own workspace: elsewhere the tabs are another workspace's.
  return slug === null ? null : { slug, shown: place.frame === conversation.workspace && place.worktree === slug };
}

/** Whether a conversation outside any workspace can be moved now: on the person's turn, or done. */
export function canMove(state: ConversationState): boolean {
  return state === "your-turn" || state === "done";
}

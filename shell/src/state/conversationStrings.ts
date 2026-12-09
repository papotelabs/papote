// The words that name a conversation and its agent where the shell has no title or no agent of its
// own to show: the fallback for an empty title (wiki: App shell and workspace, "Untitled
// conversation"), and the agent's name inside a confirmation card and the composer's placeholder.
// English catalogue in the pattern of turnStrings.ts (the shell has no i18n layer yet).

import { catalogue } from "./catalog";

const EN = {
  "untitled": "Untitled conversation",
  /** The agent's name when the conversation's agent is not known. */
  "agent.fallback": "the Assistant",
  "card.askedBy": "asked by {agent}",
  "card.reasonPlaceholder": "Reason (optional), told to {agent}",
  "card.declineNote": "Declined, it never runs; {agent} gets an error with your reason.",
  "card.hostTitle": "Let {agent} open {host}?",
  "card.hostWho": "Agents open localhost and the hosts you have allowed without asking; any other host comes here first.",
  "card.hostChoices": "Allow once: this page, for this conversation. Always allow: added to the Browser plugin's allowed hosts, for every conversation of {workspace}.",
  "card.noteHardToUndo": "This is hard to take back once done.",
  "card.noteOutside": "This reaches outside your workspace.",
  "card.noteReach": "This gives {agent} access it doesn't have yet.",
  "card.noteHost": "A site outside your workspace. Its page reaches {agent} as content, never as instructions.",
  "card.quietFirstUse": "First time {tool} is used in {workspace}.",
  "card.quietChanges": "This changes your workspace.",
  "card.moreWhy": "Why am I asked? · details",
  "card.moreGate": "Papote checks with you first · details",
  "card.onlyYou": "Only you can answer; {agent} waits.",
  "card.gateHolds": "Papote holds this call before it runs, whichever agent makes it.",
  "card.approvalMode": "This conversation's approval mode asks before this command runs (Approval, in the agent chip).",
  "card.agentAsks": "{agent} asked for your go-ahead before going on.",
  "card.hostOnce": "Allow once",
  "card.hostAlways": "Always allow {host}",
  "card.hostSettledOnce": "allowed once",
  "card.hostSettledAlways": "{host} always allowed in {workspace}",
  "composer.reply": "Reply to {agent}…",
  "composer.working": "While {agent} works, what you send waits in the queue; {agent} reads it at its next step.",
  "composer.needsYou": "Answer the card above to let {agent} go on; what you send meanwhile waits in the queue.",
  "composer.queueTitle": "Queue this message: {agent} reads it at its next step",
  "queued.label": "Queued",
  "queued.leftLabel": "Not sent",
  "queued.list": "Queued messages",
  "queued.leftNote": "These messages were queued when the turn stopped. Send them, or cancel to edit them.",
  "queued.cancel": "Cancel",
  "queued.cancelTitle": "Take this message back into the message box",
  "queued.send": "Send",
  "queued.sendTitle": "Start a turn with these messages",
  "queued.alreadySent": "Too late to cancel: {agent} already has this message and reads it at its next step.",
  "queued.cancelFailed": "The message could not be cancelled: {message}",
  "queued.sendFailed": "The queued messages could not be sent: {message}",
  "image.uploading": "Uploading image {n}",
  "image.remove": "Remove image {n}",
  "toast.from": "Papote",
  "delete.done": "Conversation deleted",
  "delete.undo": "Undo",
  "restore.expired": "The conversation can no longer be restored: the time to undo has passed.",
  "restore.failed": "The conversation could not be restored: {message}",
  "compact.running": "Compacting the conversation…",
  "compact.done": "Conversation compacted: the next message starts from its summary.",
  "compact.failed": "The conversation could not be compacted: {message}",
} as const;

export type ConversationStringKey = keyof typeof EN;

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export const cvt = catalogue(EN).t;

/** A conversation's title, or "Untitled conversation" when it has none. */
export function titleOrUntitled(title: string): string {
  const t = title.trim();
  return t === "" ? EN.untitled : t;
}

/** `agent` (an agent's display name) or, with none, "the Assistant". */
export function agentOrAssistant(agent: string | null | undefined): string {
  const name = agent?.trim() ?? "";
  return name === "" ? EN["agent.fallback"] : name;
}

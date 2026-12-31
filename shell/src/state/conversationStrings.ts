// The words that name a conversation and its agent where the shell has no title or no agent of its
// own to show: the fallback for an empty title (wiki: App shell and workspace, "Untitled
// conversation"), and the agent's name inside a confirmation card and the composer's placeholder.
// English catalogue in the pattern of turnStrings.ts (the shell has no i18n layer yet).

import { catalogue } from "./catalog";

const EN = {
  "untitled": "Untitled conversation",
  /** A `conversation:` link's chip with no label of its own (ui/links/LinkChip.tsx). */
  "link.chip": "Conversation",
  /** The banner of a hidden automated run, opened read only (ui/dock/AutomatedRun.tsx). */
  "run.banner": "Automated run of the note {note} on {plugin}, {date}",
  "run.label": "Automated run, read only",
  /** The agent's name when the conversation's agent is not known. */
  "agent.fallback": "the Assistant",
  /** An answered card saved before its asker was recorded, when nothing proves which agent asked. */
  "agent.unknown": "the agent",
  "card.askedBy": "asked by {agent}",
  "card.reasonPlaceholder": "Reason (optional), told to {agent}",
  "card.declineNote": "Declined, it never runs; {agent} gets an error with your reason.",
  "card.hostTitle": "Let {agent} open {host}?",
  "card.hostWho": "Agents open localhost and the hosts you have allowed without asking; any other host comes here first.",
  "card.hostChoices": "Allow once: this page, for this conversation. Always allow: added to the Browser plugin's allowed hosts, for every conversation of {workspace}.",
  "card.noteHardToUndo": "This is hard to take back once done.",
  "card.noteOutside": "This reaches outside your workspace.",
  "card.noteReach": "This gives {agent} access it doesn't have yet.",
  /** A permission card (`grant`): the plugin gets the item, not the agent that asked for it. */
  "card.noteGrant": "{plugin} gets this permission in {workspace}, not the agent: its tools use it from then on, whichever agent calls them.",
  "card.noteGrantLarge": "A large permission. {plugin} gets it in {workspace}, not the agent: its tools use it from then on, whichever agent calls them.",
  /** The item asked, its size as a badge, and the asker's reason quoted (ui/cards/GrantFacts.tsx). */
  "card.grantItem": "Permission asked",
  "card.grantSize": "{size} permission",
  "card.grantSize.small": "Small",
  "card.grantSize.medium": "Medium",
  "card.grantSize.large": "Large",
  "card.grantSays": "{who} says:",
  "card.grantQuoted": "“{reason}”",
  "card.grantAllow": "Allow",
  "card.grantDeny": "Deny",
  "card.grantReason": "Add a reason",
  "card.grantDenyWithReason": "Deny with this reason",
  "card.noteHost": "A site outside your workspace. Its page reaches {agent} as content, never as instructions.",
  "card.quietFirstUse": "First time {tool} is used in {workspace}.",
  "card.quietChanges": "This changes your workspace.",
  "card.moreWhy": "Why Papote asks you · details",
  "card.moreGate": "Papote checks with you first · details",
  "card.onlyYou": "Only you can answer; {agent} waits.",
  "card.gateHolds": "Papote holds this call before it runs, whichever agent makes it.",
  "card.approvalMode": "This conversation's approval mode asks before this command runs (Approval, in the agent chip).",
  /** The gate card of a command with choices (Allow once, Always allow, Never): what the last two write. */
  "card.gateChoices": "Always allow adds {target} at the top of this conversation's approval level in {workspace}; Never adds it to {workspace}'s Always deny list. Both are in Settings › Agents & models › Approval levels.",
  "card.agentAsks": "{agent} asked for your go-ahead before going on.",
  "card.hostOnce": "Allow once",
  "card.hostAlways": "Always allow {host}",
  "card.hostSettledOnce": "allowed once",
  "card.hostSettledAlways": "{host} always allowed in {workspace}",
  /** A plugin's own `confirm.ask` (source `plugin`): its head line, `{plugin}` its name. */
  "card.pluginAsks": "{plugin} asks",
  "card.pluginNotPapote": "a plugin, not Papote · during {agent}'s tool call",
  "card.pluginTarget": "On",
  "card.pluginWarnings": "Warnings from {plugin}",
  /** The type-to-confirm field's label, cut around `{text}` (drawn in mono). */
  "card.typeToConfirm": "Type {text} to confirm",
  "card.typeFirst": "Type the text above first",
  "card.pluginWho": "{plugin} asked for your go-ahead in the middle of its tool call; the words above are the plugin's own.",
  /** An account card's (`accountCard`): Papote wrote it, only the quoted reason is the plugin's. */
  "card.pluginWhoAccount": "{plugin} asked for your go-ahead in the middle of its tool call; Papote wrote the words above, except the quoted reason, which is the plugin's own.",
  "card.pluginDecline": "Declined, {plugin} is told and does not go on with it.",
  "card.pluginExpired": "Expired: the plugin's call ended before an answer",
  // The new-conversation form's own-working-folder switch (ui/dock/OwnFolderSwitch.tsx)
  "ownFolder.label": "Own working folder",
  "ownFolder.hint": "A folder of its own, made when you send the first message. Other agents can work in the workspace meanwhile.",
  "ownFolder.defaultOn": "On by default in this workspace:",
  "ownFolder.defaultOff": "Off by default in this workspace:",
  "ownFolder.settings": "Settings › Workspace › Folder",
  // The header's working-folder chip (ui/dock/WorkingFolderChip.tsx)
  "folderChip.title": "Works in its own folder: {label}\n{path}",
  "folderChip.sharedTitle": "Works in a folder it does not own: {label}\n{path}",
  // A folder the conversation works in without owning it (state/sharedFolder.ts): in the chip's
  // popover, the end dialog and a card's choices; the shorter ones under a menu's End conversation.
  // `note` and `end` when a conversation owns the folder (`preparedBy.sharedFolder`), which is not
  // always the one that prepared this one (A owns it, B shares it and prepares C in it): none of them
  // names the preparer. The `Other` ones when no conversation owns it (a folder a plugin proposed).
  "sharedFolder.note": "This folder was made for another conversation: only that conversation can merge, push or discard it.",
  "sharedFolder.noteOther": "This folder was not made for this conversation: it cannot merge, push or discard it.",
  "sharedFolder.end": "the folder stays with the conversation it was made for",
  "sharedFolder.endOther": "the folder stays: it was not made for this conversation",
  // The review of a conversation an agent prepared (`papote.call_agent`, mode `new`), its task unsent (ui/dock/ReviewPanel.tsx)
  "review.title": "Review before sending",
  /** Cut around `{agent}`, a link to the conversation that prepared this one. */
  "review.preparedBy": "Prepared by {agent}. Nothing runs until you send the task.",
  "review.openPreparer": "Open the conversation that prepared this one",
  "review.openPreparerTitled": "Open the conversation that prepared this one: {title}",
  /** Its settings, each saved at once (ui/dock/ReviewSetup.tsx). */
  "review.titleField": "Title",
  "review.runsWith": "Runs with",
  "review.agent": "Agent",
  "review.provider": "Provider",
  "review.model": "Model",
  /** A model its provider no longer offers, kept until another is picked. */
  "review.modelGone": "{model} (not offered)",
  "review.effort": "Effort",
  "review.noEffort": "This model has no effort setting.",
  "review.choicesLoading": "Loading the choices…",
  "review.choicesFailed": "The choices could not be listed: {message}",
  "review.retry": "Retry",
  "review.approval": "Approval",
  "review.worksIn": "Works in",
  /** The Works in select's options (`conversation.setWorkPlace`). */
  "review.place.workspace": "The workspace folder",
  "review.place.own": "A folder of its own",
  "review.place.shared": "The folder of the conversation that prepared it",
  "review.folder.shared": "shared with the conversation that prepared this one",
  "review.folder.own": "its own folder",
  "review.folder.ownPending": "Made when you send the task.",
  "review.tags": "Tags",
  "review.tagPlaceholder": "Add a tag…",
  "review.tagRemove": "Remove the tag {tag}",
  "review.task": "Task",
  "review.hint": "Edit the task as needed. Enter sends it; Shift+Enter starts a new line.",
  "review.send": "Send ↵",
  "review.sending": "Sending…",
  /** Reject: the conversation is deleted, its task never sent, and the agent that prepared it told. */
  "review.reject": "Reject",
  "review.rejectReason": "Reason (optional), told to {agent}",
  "review.rejectNote": "The conversation is deleted and its task never sent; {agent} is told, with your reason.",
  "review.rejectConfirm": "Reject and delete",
  "review.rejecting": "Rejecting…",
  "review.rejectCancel": "Cancel",
  "folderChip.details": "Working folder details",
  "folderChip.folder": "Folder",
  "composer.reply": "Reply to {agent}…",
  "composer.working": "While {agent} works, what you send waits in the queue; {agent} reads it at its next step.",
  "composer.needsYou": "Answer the card above to let {agent} go on; what you send meanwhile waits in the queue.",
  "composer.queueTitle": "Queue this message: {agent} reads it at its next step",
  "composer.compacting": "The conversation is being compacted: send your message once it is done.",
  "composer.compactingTitle": "Wait until the conversation is compacted",
  // A conversation a plugin proposed (`conversation.propose`), its task still unsent (ProposedNote.tsx)
  "composer.proposed": "Proposed by {plugin} — review the task, then Send",
  "queued.label": "Queued",
  "queued.leftLabel": "Not sent",
  "queued.list": "Queued messages",
  "queued.leftNote": "These messages were queued when the turn stopped. Send them, or cancel to edit them.",
  "queued.cancel": "Cancel",
  "queued.cancelTitle": "Take this message back into the message box",
  /** Cancel on a queued notice from Papote or message from another agent: removed, never taken into the person's draft. */
  "queued.removeTitle": "Remove this message before the agent reads it",
  "queued.send": "Send",
  "queued.sendTitle": "Start a turn with these messages",
  "queued.alreadySent": "Too late to cancel: {agent} already has this message and reads it at its next step.",
  "queued.cancelFailed": "The message could not be cancelled: {message}",
  "queued.sendFailed": "The queued messages could not be sent: {message}",
  "image.uploading": "Uploading image {n}",
  "image.remove": "Remove image {n}",
  "toast.from": "Papote",
  /** The state chip of a prepared or proposed conversation whose task is unsent (Dock.tsx's StateChip). */
  "state.unsent": "Not sent",
  "state.unsentHint": "Its task waits to be sent",
  /** The toasts after a delete, a Reject and an End: `{title}` clipped (`namedToast`). */
  "delete.done": "“{title}” deleted",
  "delete.doneUntitled": "Untitled conversation deleted",
  "review.rejectedNamed": "“{title}” rejected",
  "review.rejectedUntitled": "Untitled conversation rejected",
  "end.done": "“{title}” ended",
  "end.doneUntitled": "Untitled conversation ended",
  "end.undoFailed": "The conversation could not be put back: {message}",
  "export.saved": "Saved as {file} in your downloads",
  "export.failed": "The conversation could not be exported: {message}",
  "export.gone": "This conversation no longer exists.",
  "delete.undo": "Undo",
  "restore.expired": "The conversation can no longer be restored: the time to undo has passed.",
  "restore.failed": "The conversation could not be restored: {message}",
  /** The veil over a conversation being compacted (ui/dock/CompactingVeil.tsx): its title. */
  "compact.running": "Compacting the conversation…",
  /** The state chip of a conversation being compacted (the list's row, the header). */
  "compact.chip": "Compacting…",
  /** Under the veil's title: `{elapsed}` is a counting clock (0:23), `{tokens}` the context's size (182k). */
  "compact.detail": "{elapsed} · usually under a minute",
  "compact.detailTokens": "~{tokens} tokens into a summary · {elapsed} · usually under a minute",
  /** The veil lifted: one line above the composer, `{elapsed}` as above. */
  "compact.lifted": "Compacting the conversation… · {elapsed}",
  "compact.lift": "Hide veil to read",
  "compact.cover": "Show veil",
  "compact.failed": "The conversation could not be compacted: {message}",
  /** The buttons floating at the bottom right of the messages (ui/dock/ScrollEnds.tsx). */
  "ends.top": "Go to the top",
  "ends.bottom": "Go to the latest message",
} as const;

export type ConversationStringKey = keyof typeof EN;

const words = catalogue(EN);
/** The text of `key`, its `{name}` placeholders filled from `values`. */
export const cvt = words.t;
/** The text of `key` cut around its `{slot}`: what goes before and after an element drawn there. */
export const cvtAround = words.around;

/** A conversation's title, or "Untitled conversation" when it has none. */
export function titleOrUntitled(title: string): string {
  const t = title.trim();
  return t === "" ? EN.untitled : t;
}

/** The most characters of a title a toast names; a longer one is cut, with an ellipsis. */
const TOAST_TITLE_MAX = 48;

/**
 * A toast naming one conversation (`named`, its `{title}` clipped to {@link TOAST_TITLE_MAX}), or
 * `untitled` when it has no title: "“Weekly report” deleted", "Untitled conversation deleted".
 */
export function namedToast(title: string, named: ConversationStringKey, untitled: ConversationStringKey): string {
  const t = title.trim().replace(/\s+/g, " ");
  if (t === "") return words.t(untitled);
  // Cut between characters as the person sees them, never inside an emoji or an accent.
  const chars = Array.from(new Intl.Segmenter().segment(t), (s) => s.segment);
  const clipped = chars.length > TOAST_TITLE_MAX ? `${chars.slice(0, TOAST_TITLE_MAX - 1).join("").trimEnd()}…` : t;
  return words.t(named, { title: clipped });
}

/** `agent` (an agent's display name) or, with none, "the Assistant". */
export function agentOrAssistant(agent: string | null | undefined): string {
  const name = agent?.trim() ?? "";
  return name === "" ? EN["agent.fallback"] : name;
}

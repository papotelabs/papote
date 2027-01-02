// The shell's one connection and its subscriptions, and the actions views call. Views read
// stores from here; none of them sees the socket.

import type { ActivityListParams } from "@bindings/ActivityListParams";
import type { ActivityListResult } from "@bindings/ActivityListResult";
import type { ActivitySnapshot } from "@bindings/ActivitySnapshot";
import type { CardAnswer } from "@bindings/CardAnswer";
import type { ChoicePatch } from "@bindings/ChoicePatch";
import type { Conversation } from "@bindings/Conversation";
import type { ConversationExportResult } from "@bindings/ConversationExportResult";
import type { ConversationSendResult } from "@bindings/ConversationSendResult";
import type { ConversationSnapshot } from "@bindings/ConversationSnapshot";
import type { ConversationsSnapshot } from "@bindings/ConversationsSnapshot";
import type { SettingsPatch } from "@bindings/SettingsPatch";
import type { WorkPlace } from "@bindings/WorkPlace";
import type { Workspace } from "@bindings/Workspace";
import type { WorkspaceDeleteParams } from "@bindings/WorkspaceDeleteParams";
import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import type { WorkspacesSnapshot } from "@bindings/WorkspacesSnapshot";
import { createEffect, createMemo, createRoot, untrack, type Accessor } from "solid-js";
import { Connection } from "../api/connection";
import { getLaunch, isBrowserMode } from "../api/launch";
import { sessionLost, setConnectionStop } from "./browserAuth";
import { RpcFailure, codes } from "../api/rpc";
import { Topics, type TopicState } from "../api/topics";
import { pruneDrafts, setDraft } from "./drafts";
import { forgetKeptWorkspace, pruneKeptConversations, pruneKeptWorkspaces } from "./kept";
import { pruneNotes } from "./preparedNotes";
import { markSecret, setSecretLookup } from "./secretConversation";
import { reportFirstMessageFailure } from "./startFailure";
import { stopTurn } from "./stop";
import { useTopicOf } from "./useTopic";
import { findWorkspaceOf } from "./workspaceOf";
import { workspaceListOf, type WorkspaceList } from "./workspaceList";

// The browser's socket, opened with the constructor taken at boot (api/guard.ts, connection.ts's `openWebSocket`).
// In a browser tab (no app, no dev server) a refused or ended session goes back to the sign-in screen.
export const connection = new Connection({ getLaunch, ...(isBrowserMode() ? { onAuthLost: () => { sessionLost(); } } : {}) });
// Sign out stops this connection first (state/browserAuth.ts).
setConnectionStop(() => { connection.stop(); });
export const topics = new Topics(connection);

/**
 * The workspaces (Home, the switcher, the pickers), from the topic `workspaces`, held for the
 * shell's life: a create, rename, delete or settings change in any window arrives as a patch.
 */
const workspaceList = createRoot(() => {
  const handle = topics.acquire<WorkspacesSnapshot>("workspaces");
  const list = createMemo(() => workspaceListOf(handle.state));
  // The first list of the session forgets the kept UI state of workspaces it no longer has.
  let pruned = false;
  createEffect(() => {
    const { status, list: all } = list();
    if (pruned || status !== "ready") return;
    pruned = true;
    const slugs = new Set(all.map((w) => w.slug));
    untrack(() => { pruneKeptWorkspaces((slug) => slugs.has(slug)); });
  });
  return list;
});
export const workspaces: WorkspaceList = {
  get status() { return workspaceList().status; },
  get error() { return workspaceList().error; },
  get list() { return workspaceList().list; },
};

/** Starts the connection; called once by main.tsx. */
export function startClient(): void {
  connection.start();
}

/** A failure in words for the person, never with the token or a stack. */
export function messageOf(error: unknown): string {
  if (error instanceof RpcFailure) {
    switch (error.code) {
      case codes.disconnected:
        return "Not connected to Papote's backend. Try again once it is back.";
      case codes.busy:
        return "Papote is busy with this conversation. Try again in a moment.";
      default:
        return error.message;
    }
  }
  return error instanceof Error ? error.message : "Something went wrong.";
}

/** Subscribes to a topic while the calling component lives (see useTopicOf). */
export function useTopic<T>(name: Accessor<string | null>): Accessor<TopicState<T>> {
  return useTopicOf<T>(topics, name);
}

export function useWorkspace(slug: Accessor<string | null>): Accessor<TopicState<WorkspaceSnapshot>> {
  return useTopic<WorkspaceSnapshot>(() => {
    const s = slug();
    return s === null ? null : `workspace/${s}`;
  });
}

export function useConversation(id: Accessor<string | null>): Accessor<TopicState<ConversationSnapshot>> {
  return useTopic<ConversationSnapshot>(() => {
    const c = id();
    return c === null ? null : `conversation/${c}`;
  });
}

/** A workspace's activity log (`workspace/<slug>/activity`, state/activity.ts), while the caller lives. */
export function useActivity(slug: Accessor<string | null>): Accessor<TopicState<ActivitySnapshot>> {
  return useTopic<ActivitySnapshot>(() => {
    const s = slug();
    return s === null ? null : `workspace/${s}/activity`;
  });
}

/**
 * A conversation's header from a list a view already holds (Home's `conversations`, a workspace's
 * own), for the opening view to say how long it is before its snapshot loads; undefined when none
 * holds it. Subscribes to nothing.
 */
export function knownConversation(id: string): Conversation | undefined {
  // The topics' snapshots are typed by their name, as useTopic's are.
  const all = (topics.peek("conversations") as ConversationsSnapshot | undefined)?.conversations[id];
  if (all) return all;
  for (const w of workspaces.list) {
    const own = (topics.peek(`workspace/${w.slug}`) as WorkspaceSnapshot | undefined)?.conversations[id];
    if (own) return own;
  }
  return undefined;
}

// The stores that persist by conversation id ask whether one is secret (state/secretConversation.ts).
setSecretLookup((id) => {
  const known = knownConversation(id);
  return known === undefined ? undefined : known.secret === true;
});

let draftsPruned = false;

/**
 * Every conversation's header, of every workspace and outside any (Home's panel). The first
 * snapshot of the session also prunes the drafts of conversations it no longer lists.
 */
export function useConversations(): Accessor<TopicState<ConversationsSnapshot>> {
  const state = useTopic<ConversationsSnapshot>(() => "conversations");
  createEffect(() => {
    const data = state().data;
    if (draftsPruned || data === undefined) return;
    draftsPruned = true;
    untrack(() => {
      const listed = (id: string) => (data.conversations[id] ?? null) !== null;
      pruneDrafts(listed);
      pruneNotes(listed);
      pruneKeptConversations(listed);
    });
  });
  return state;
}

// Actions. Each returns what the backend answered, or throws an RpcFailure the view shows.

/**
 * Creates a conversation in `workspace`, or outside any workspace when it is null, with the agent,
 * provider, model and effort of `choice` where they differ from the defaults. `ownWorkingFolder`:
 * whether it works in a folder of its own (the form's switch); absent, the workspace's setting decides.
 * `secret`: a secret conversation, kept in the backend's memory only; rejects with the backend's
 * refusal (`-32602`) on a provider that cannot run one.
 */
export async function createConversation(workspace: string | null, choice?: ChoicePatch, ownWorkingFolder?: boolean, secret?: boolean): Promise<string> {
  const result = await connection.request("conversation.create", {
    ...(workspace === null ? {} : { workspace }),
    ...(choice === undefined ? {} : { choice }),
    ...(ownWorkingFolder === undefined ? {} : { ownWorkingFolder }),
    ...(secret === true ? { secret } : {}),
  });
  if (secret === true) markSecret(result.conversation.id);
  return result.conversation.id;
}

/**
 * Starts a conversation with its first message: `create`, then `send`. A failed `create` throws
 * (nothing exists; the caller keeps the text). A failed `send` does not: the conversation exists,
 * so it opens with the text unsent in its composer rather than start another one on the next
 * try; sending it again there shows the error. Answers the new conversation's id.
 */
export async function startConversation(
  workspace: string | null,
  text: string,
  choice?: ChoicePatch,
  attached?: FirstAttachments,
  ownWorkingFolder?: boolean,
): Promise<string> {
  const id = await createConversation(workspace, choice, ownWorkingFolder);
  try {
    // The images and files go up once the conversation exists (`attachment.add` and `addFile`
    // name it); one that fails stays on its thumbnail or chip in the composer, and the message
    // goes with those that are up.
    const attachments = attached ? await attached.upload(id) : [];
    // Sent before opening it: its first patches land in the snapshot the view loads.
    await sendMessage(id, text, attachments);
    attached?.sent(id);
  } catch (error) {
    setDraft(id, text);
    reportFirstMessageFailure(id, messageOf(error));
  }
  return id;
}

/** The images and files of a first message, uploaded into the conversation just created. */
export interface FirstAttachments {
  /** Uploads them into `conversation`; answers the ids of those that went up, images first, in order. */
  upload: (conversation: string) => Promise<readonly string[]>;
  /** The message went with them. */
  sent: (conversation: string) => void;
}

/** Moves a conversation from outside any workspace into `workspace`; its patches come first. */
export async function moveConversation(conversation: string, workspace: string): Promise<void> {
  await connection.request("conversation.move", { conversation, workspace });
}

/** Marks a conversation done, ends it or reopens it (`your-turn`); its patches come first. */
export async function setConversationState(conversation: string, state: "done" | "ended" | "your-turn"): Promise<void> {
  await connection.request("conversation.setState", { conversation, state });
}

/** Resumes an interrupted conversation (answers its turn-failed card with Resume); its patches come first. Rejects with `-32002` when it has no such card. */
export async function resumeConversation(conversation: string): Promise<void> {
  await connection.request("conversation.resume", { conversation });
}

/** Renames a conversation; its patches come first. Rejects with `-32602` (bad title) or `-32002` (a turn runs). */
export async function renameConversation(conversation: string, title: string): Promise<void> {
  await connection.request("conversation.rename", { conversation, title });
}

/**
 * Compacts a conversation on the person's turn: the model's view shrinks to a summary (or the
 * provider's own compaction); `with` picks the model, else the conversation's. Its patch comes
 * first.
 */
export async function compactConversation(conversation: string, with_?: { provider: string; model: string }): Promise<void> {
  await connection.request("conversation.compact", with_ ? { conversation, with: with_ } : { conversation });
}

/**
 * Asks the server to explain a card in plain words (hidden model call, no conversation of its
 * own): `card` is the card's Markdown, at most 16000 characters. Answers the Markdown; rejects
 * with `-32602` for bad params, else with the server's message.
 */
export async function explainCard(conversation: string, card: string): Promise<string> {
  const result = await connection.request("card.explain", { conversation, card });
  return result.text;
}

/**
 * Deletes a conversation; answers how long, in ms, `restoreConversation` may undo it. Its draft
 * stays until that window is over (conversationDelete.ts), so Undo brings it back too.
 */
export async function deleteConversation(conversation: string): Promise<number> {
  const result = await connection.request("conversation.delete", { conversation });
  return result.undoMs;
}

/**
 * Rejects a conversation an agent prepared, its task unsent: deleted as `deleteConversation` does
 * (answers the same undo window) and its preparer told, with `reason` when not blank.
 */
export async function rejectConversation(conversation: string, reason: string): Promise<number> {
  const r = reason.trim();
  const result = await connection.request("conversation.reject", r === "" ? { conversation } : { conversation, reason: r });
  return result.undoMs;
}

/**
 * Replaces a conversation's tags (`[]` clears; the server normalises them); answers them as kept.
 * Its patch comes first. Rejects with `-32602` for a refused list, `-32002` while a turn runs.
 */
export async function setConversationTags(conversation: string, tags: readonly string[]): Promise<string[]> {
  const result = await connection.request("conversation.setTags", { conversation, tags: [...tags] });
  return result.conversation.tags;
}

/** Where a conversation an agent prepared is to work, before its task is sent; its patch comes first. */
export async function setWorkPlace(conversation: string, place: WorkPlace): Promise<void> {
  await connection.request("conversation.setWorkPlace", { conversation, place });
}

/** Brings a deleted conversation back, within the undo window. */
export async function restoreConversation(conversation: string): Promise<void> {
  await connection.request("conversation.restore", { conversation });
}

/** The conversation as a document to save (redacted by the server), and the file name to offer. */
export async function exportConversation(conversation: string): Promise<ConversationExportResult> {
  return connection.request("conversation.export", { conversation });
}

/**
 * The message, with the images and files uploaded for it (`attachment.add`, `addFile`), in their order. On the person's
 * turn it starts a turn (`{ turn }`); while a turn runs or waits on a card it is queued in it
 * (`{ queued }`: its id, already patched into the conversation). Rejects as `conversation.send`.
 */
export async function sendMessage(conversation: string, text: string, attachments: readonly string[] = []): Promise<ConversationSendResult> {
  return connection.request("conversation.send", attachments.length > 0 ? { conversation, text, attachments: [...attachments] } : { conversation, text });
}

/**
 * Takes back a queued message: it leaves the conversation as a patch, and its images are unsent
 * attachments of it again. Rejects `-32002` once the agent read it or was handed it.
 */
export async function unqueueMessage(conversation: string, message: string): Promise<void> {
  await connection.request("conversation.unqueue", { conversation, message });
}

/**
 * Starts a turn from the queued messages left on the person's turn (after a restart). Rejects
 * `-32002` when none is left or a turn is under way.
 */
export async function sendQueuedMessages(conversation: string): Promise<void> {
  await connection.request("conversation.sendQueued", { conversation });
}

/** Stops the conversation's turn; its effect comes as patches. Retries briefly while busy. */
export async function stopConversation(conversation: string): Promise<void> {
  await stopTurn(conversation, { request: (id) => connection.request("conversation.stop", { conversation: id }) });
}

export async function answerCard(card: string, answer: CardAnswer): Promise<void> {
  await connection.request("card.answer", { card, answer });
}

/** A page of a workspace's Activity log from the store (`activity.list`), newest first. */
export function listActivity(params: ActivityListParams): Promise<ActivityListResult> {
  return connection.request("activity.list", params);
}

/**
 * Changes some of a workspace's settings. The open workspace gets the new values as its topic's
 * patch, the list as the `workspaces` topic's.
 */
export async function setSettings(workspace: string, settings: SettingsPatch): Promise<void> {
  await connection.request("settings.set", { workspace, settings });
}

/** A new workspace named `name`, in `folder` when given; answers it as saved (its slug the server's). */
export async function createWorkspace(name: string, folder: string | null): Promise<Workspace> {
  const result = await connection.request("workspace.create", folder === null ? { name } : { name, folder });
  return result.workspace;
}

/** Renames a workspace; its slug, and so its address, stays. */
export async function renameWorkspace(workspace: string, name: string): Promise<Workspace> {
  const result = await connection.request("workspace.rename", { workspace, name });
  return result.workspace;
}

/** A workspace as the server has it now (a fresh `workspace.list`), or null when it is gone. */
export async function readWorkspace(slug: string): Promise<Workspace | null> {
  const result = await connection.request("workspace.list", {});
  return result.workspaces.find((w) => w.slug === slug) ?? null;
}

/**
 * Deletes a workspace: its conversations go to no workspace; its folder stays on disk, or goes to
 * the system's trash with `deleteFolder` (wiki: Backend design, `workspace.delete`).
 */
export async function deleteWorkspace(params: WorkspaceDeleteParams): Promise<void> {
  await connection.request("workspace.delete", params);
  forgetKeptWorkspace(params.workspace);
}

/**
 * Finds a conversation's workspace, for the `/c/<id>` entry address: its slug, or null for a
 * conversation outside any workspace. Abort `signal` when the answer is no longer wanted.
 */
export function workspaceOf(conversation: string, signal?: AbortSignal): Promise<string | null> {
  return findWorkspaceOf(topics, conversation, signal);
}

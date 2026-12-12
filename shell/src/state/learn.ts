// Learning from conversations (wiki: Learning from conversations, 1. What the person does): the
// confirmation the menus open (LearnDialog.tsx draws it) and the calls behind it. Both entry
// points, the ⋯ menu's "Learn from this conversation" and the list selection's "Learn from them",
// open the same confirmation. Which conversations fit is learnOffers.ts's.

import type { ChoicePatch } from "@bindings/ChoicePatch";
import type { LearnEstimate } from "@bindings/LearnEstimate";
import { createSignal } from "solid-js";
import { connection } from "./client";
import type { LearnRow as Row } from "./learnOffers";
import { entryTarget, framedWorkspace, navigate, withConversation } from "./router";

/** The teacher's agent name, as on its conversations. */
export const TEACHER = "papote.teacher";

/** What the confirmation is about: the workspace and the conversations selected. */
export interface LearnRequest {
  workspace: string;
  rows: Row[];
}

const [request, setRequest] = createSignal<LearnRequest | null>(null);

/** The confirmation open now, or null. */
export const learnRequest = request;

/** Opens the confirmation for `rows` (all of one workspace, each learnable). */
export function openLearn(rows: readonly Row[]): void {
  const workspace = rows[0]?.workspace;
  if (workspace === null || workspace === undefined) return;
  setRequest({ workspace, rows: [...rows] });
}

export function closeLearn(): void {
  setRequest(null);
}

/** The model the teacher would run on, and about what it would read and cost. */
export async function estimateLearning(r: LearnRequest, choice?: ChoicePatch): Promise<LearnEstimate> {
  return connection.request("conversation.learnEstimate", {
    workspace: r.workspace,
    conversations: r.rows.map((c) => c.id),
    ...(choice ? { choice } : {}),
  });
}

/** Starts the teacher and opens its conversation. */
export async function startLearning(r: LearnRequest, choice?: ChoicePatch): Promise<void> {
  const result = await connection.request("conversation.learn", {
    workspace: r.workspace,
    conversations: r.rows.map((c) => c.id),
    ...(choice ? { choice } : {}),
  });
  // In place where the page holds the workspace's panel; a bare `/w/<ws>` would show its first tab.
  const framed = framedWorkspace();
  navigate(framed === r.workspace ? withConversation(result.conversation.id) : entryTarget(result.conversation.id, r.workspace, ""));
}

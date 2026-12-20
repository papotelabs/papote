// Workspaces, conversations and snapshots for the pre-flight's watch, shared by
// runningWatch.test.ts and runningWatch.hostile.test.ts.

import type { Conversation } from "@bindings/Conversation";
import type { ConversationState } from "@bindings/ConversationState";
import type { Workspace } from "@bindings/Workspace";
import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";

const NAMES: Record<string, string> = { dev: "Dev", diet: "Diet plan" };

/** `dev` is Dev, `diet` Diet plan; any other slug is its own name. */
export function workspace(slug: string): Workspace {
  return { slug, name: NAMES[slug] ?? slug, settings: { maxStepsPerTurn: 100, maxCostPerTurn: 5, activityKeepDays: 30, activityMaxEntries: 10000, pluginIdleMinutes: 10, instructionsMaxBytes: 8192, readPageMaxBytes: 30000, ownWorkingFolderByDefault: true, commandTimeoutSeconds: 120, commandMaxOutputKib: 4096, commandResultLines: 200, commandResultChars: 30000, commandHeadLines: 60, commandReadLines: 400, commandTrimLines: 100, commandOutputsKeepDays: 30, commandOutputsMaxMib: 200, claudeStartSeconds: 60, claudeIdleMinutes: 10, claudeMaxProcesses: 4, claudeMaxMemoryMb: 4096, messageWaitMinutes: 10 }, folder: null, avatar: null };
}

export function conversation(id: string, ws: string, state: ConversationState): Conversation {
  return { id, workspace: ws, title: id, state, agent: "assistant", provider: "anthropic", model: "m", effort: null, costMicros: 0, createdAt: 1, updatedAt: 2, tags: [], approvalMode: "ask-large", messageCount: 0, modelChosen: false, effortChosen: false };
}

export function snapshot(slug: string, conversations: Conversation[]): WorkspaceSnapshot {
  return { workspace: workspace(slug), conversations: Object.fromEntries(conversations.map((c) => [c.id, c])), agentDefaults: {}, generalAgentDefault: null, prepared: {} };
}

/** The topic a `sub` or `unsub` call names. */
export const topicOf = (call: { params: unknown }) => (call.params as { topic: string }).topic;

// "Ask the Settings agent" (Settings' side list): a new conversation of the workspace with Papote's
// Settings agent, which reads and changes settings from plain words. Started as a prepared
// conversation of no stored preset (preparedStart.ts), so nothing is rendered: the same create, the same place it opens in (over
// the Settings page), its composer empty and focused; a workspace that lacks the agent gets the
// same note. Never sends.

import type { PreparedOutcome } from "./preparedFlow";
import { startPrepared } from "./preparedStart";

/** The Settings agent's name (crates/papote-core/src/agents/mod.rs, `SETTINGS_AGENT`). */
export const SETTINGS_AGENT = "papote.settings";

/** Starts the conversation in `workspace` and opens it; a failure is said in a toast. */
export function askSettingsAgent(workspace: string): Promise<PreparedOutcome> {
  return startPrepared({ plugin: "papote", choice: { agent: SETTINGS_AGENT } }, { workspace, context: {} });
}

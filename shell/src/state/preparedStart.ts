// `startPrepared`: a click on a preset (a menu item, a wand's list) starts its conversation with the
// real effects: the workspace's options asked of the backend, `conversation.create`, the draft and
// note stores, the router. The flow itself is preparedFlow.ts. Never sends.

import { choices, workspaceAgents } from "./choices";
import { connection, createConversation, messageOf } from "./client";
import { setDraft } from "./drafts";
import { preparedHref, runPrepared, type PlaceRequest, type PreparedDeps, type PreparedOutcome, type PresetToStart, type SetupOptions } from "./preparedFlow";
import type { PresetItem } from "./preparedMenu";
import { requestComposerFocus, setNote } from "./preparedNotes";
import { navigate, route, withConversation, workspaceParam } from "./router";
import { toasts } from "./toasts";

/** What signs these toasts, said to a screen reader and on hover. */
const FROM = "Papote";
const owner = {};

/**
 * The workspace's own `ChoiceOptions`, as the new-conversation form gets them. When the request
 * fails, what the shell already holds: that workspace's agents if listed (the global list is the
 * Assistant only, so it is not used for a workspace), and the providers, which are not per
 * workspace; an unknown list is not checked, and `create`'s `-32602` retry covers it.
 */
async function optionsOf(workspace: string): Promise<SetupOptions> {
  try {
    const options = await connection.request("conversation.choices", { workspace });
    return { agents: options.agents, providers: options.providers };
  } catch {
    return { agents: workspaceAgents[workspace], providers: choices.options?.providers };
  }
}

const deps: PreparedDeps = {
  options: optionsOf,
  create: createConversation,
  setDraft,
  setNote,
  open: (conversation, workspace) => {
    requestComposerFocus(conversation);
    navigate(preparedHref(route(), conversation, workspace, withConversation, workspaceParam()));
  },
};

/**
 * Starts `preset` at the place of `request`: a new conversation with the preset's setup (less what
 * the workspace lacks, noted in it) and the expanded prompt in its composer, opened in this
 * window's panel, the composer focused. A missing fact or a failed `create` is said in a toast and
 * nothing is created.
 */
export async function startPrepared(preset: PresetToStart, request: PlaceRequest): Promise<PreparedOutcome> {
  let outcome: PreparedOutcome;
  try {
    outcome = await runPrepared(preset, request, deps);
  } catch (error) {
    outcome = { ok: false, message: messageOf(error) };
  }
  if (!outcome.ok) toasts.pushView(owner, "prepared", FROM, { text: outcome.message, tone: "danger", cause: outcome.message }, null);
  return outcome;
}

/**
 * Picks a preset of a menu or a wand: starts it at the place's workspace and facts, then calls
 * `onStarted` (the New-conversation form closes). One lacking a fact is disabled where it is
 * drawn; this does nothing for it.
 */
export async function runPreset(place: PlaceRequest & { onStarted?: (() => void) }, item: PresetItem): Promise<void> {
  if (item.missing.length > 0) return;
  const outcome = await startPrepared(item.preset, { workspace: place.workspace, context: place.context });
  if (outcome.ok) place.onStarted?.();
}

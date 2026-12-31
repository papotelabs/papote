// `startPrepared`: a click on a preset (a menu item, a wand's list) starts its conversation with the
// real effects: the workspace's options asked of the backend, `conversation.create`, the draft and
// note stores, the router. The flow itself is preparedFlow.ts. Never sends.

import { choices, workspaceAgents } from "./choices";
import { connection, createConversation, messageOf } from "./client";
import { setDraft } from "./drafts";
import type { PreparedPreset } from "@bindings/PreparedPreset";
import { wireFacts } from "./prepared";
import { openStartDialog } from "./preparedDialog";
import type { StartRequest } from "./preparedForm";
import { factsOf, preparedHref, runPrepared, type PlaceRequest, type PreparedDeps, type PreparedOutcome, type PresetToStart, type SetupOptions } from "./preparedFlow";
import { draftOf, draftPreset } from "./preparedDraft";
import type { PresetItem } from "./preparedMenu";
import type { PresetForm } from "./preparedSettings";
import { factNamesOf } from "./preparedTemplate";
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
  render: (params) => connection.request("prepared.render", params),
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
  const request: PlaceRequest = { workspace: place.workspace, context: place.context, place: item.rawPlace };
  if (item.file !== null) request.file = item.file;
  const selection = place.context["selection"];
  if (typeof selection === "string") request.selection = selection;
  // One that asks for something, or reads the machine's variables, opens the Start dialog (which sends); the others fill the composer.
  if (item.preset.needsDialog) {
    openStartDialog(startRequestOf(item.preset, request));
    place.onStarted?.();
    return;
  }
  const outcome = await startPrepared(item.preset, request);
  if (outcome.ok) place.onStarted?.();
}

/**
 * Test start (the editor): the Start dialog in draft mode for the editor's `form` (`preset`: the one
 * being edited, null for a new one), at its first place, with real env, Papote and input values and
 * a sample for each fact the template names (the editor has no place to read them from). The dialog
 * renders the draft, so an unsaved or changed preset works, and sends nothing.
 */
export function testStart(workspace: string, form: PresetForm, preset: PreparedPreset | null): void {
  const stand = draftPreset(form, preset);
  const facts: Record<string, unknown> = {};
  for (const name of factNamesOf(form.prompt)) facts[name] = `‹${name}›`;
  openStartDialog({
    ...startRequestOf(stand, { workspace, context: facts, place: stand.place }),
    test: true,
    draft: draftOf(form, preset),
  });
}

/** The dialog's request for `preset` started at `request`. */
export function startRequestOf(preset: PreparedPreset, request: PlaceRequest): StartRequest {
  const out: StartRequest = {
    workspace: request.workspace,
    preset,
    place: request.place ?? "",
    facts: wireFacts(factsOf(preset, request)),
    test: false,
  };
  if (request.file !== undefined) out.file = request.file;
  if (request.selection !== undefined) out.selection = request.selection;
  return out;
}

// `startPrepared`: a click on a preset (a menu item, a wand's list, the New menu) starts its
// conversation with the real effects: the workspace's options asked of the backend,
// `prepared.render`, `conversation.create`, the draft and note stores, the router. The flow itself
// is preparedFlow.ts. A preset with a Start dialog opens it instead (preparedDialog.ts). Never sends.

import type { ConversationCreateParams } from "@bindings/ConversationCreateParams";
import type { PresetId } from "@bindings/PresetId";
import { choices, workspaceAgents } from "./choices";
import { connection, messageOf } from "./client";
import { setDraft } from "./drafts";
import { cutFact, factsToSend } from "./prepared";
import { openStartDialog } from "./preparedDialog";
import { prt } from "./preparedStrings";
import { preparedHref, runPrepared, type PlaceRequest, type PreparedDeps, type PreparedOutcome, type PresetToStart, type SetupOptions } from "./preparedFlow";
import { corePlace, type PresetItem } from "./preparedMenu";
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

/** `conversation.create` in `workspace`, from `preset` when given (the row then says "prepared: name"). */
async function create(workspace: string, choice: ConversationCreateParams["choice"], preset?: PresetId): Promise<string> {
  const params: ConversationCreateParams = { workspace, ...(choice === undefined ? {} : { choice }), ...(preset === undefined ? {} : { preset }) };
  return (await connection.request("conversation.create", params)).conversation.id;
}

/** Opens a started or prepared conversation in this window's panel (preparedHref), its composer focused. */
export function openPrepared(conversation: string, workspace: string): void {
  requestComposerFocus(conversation);
  navigate(preparedHref(route(), conversation, workspace, withConversation, workspaceParam()));
}

const deps: PreparedDeps = {
  options: optionsOf,
  render: (params) => connection.request("prepared.render", params),
  create,
  setDraft,
  setNote,
  open: openPrepared,
};

/** Says `message` in a toast signed by Papote. */
export function sayPreparedFailure(message: string): void {
  toasts.pushView(owner, "prepared", FROM, { text: message, tone: "danger", cause: message }, null);
}

/** A Start dialog's start answered after the dialog was dropped: the message went, said with a way to open it. */
export function sayStartedLate(conversation: string, workspace: string): void {
  toasts.pushView(owner, `started:${conversation}`, FROM, { text: prt("startedLate"), tone: "success", action: { label: prt("startedLate.open") } }, () => {
    openPrepared(conversation, workspace);
  });
}

/**
 * Starts `preset` at the place of `request`: a new conversation with the preset's setup (less what
 * the workspace lacks, noted in it) and the rendered message in its composer, opened in this
 * window's panel, the composer focused. A failed render or `create` is said in a toast and
 * nothing is created.
 */
export async function startPrepared(preset: PresetToStart, request: PlaceRequest): Promise<PreparedOutcome> {
  let outcome: PreparedOutcome;
  try {
    outcome = await runPrepared(preset, request, deps);
  } catch (error) {
    outcome = { ok: false, message: messageOf(error) };
  }
  if (!outcome.ok) sayPreparedFailure(outcome.message);
  return outcome;
}

/**
 * The text selected in the open tab (`#work-area`), both ends in it; undefined when nothing is.
 * Read before a menu or a dialog takes the focus.
 */
export function selectionInTab(): string | undefined {
  const sel = window.getSelection();
  if (!sel || sel.isCollapsed) return undefined;
  const area = document.getElementById("work-area");
  if (!area || !sel.anchorNode || !sel.focusNode || !area.contains(sel.anchorNode) || !area.contains(sel.focusNode)) return undefined;
  const text = sel.toString();
  return text.trim() === "" ? undefined : text;
}

/** A place's `papote.selection`: the code editor's selected text (its `selection` fact), else the open tab's. */
export function selectionOf(context: Readonly<Record<string, unknown>>, inTab: string | undefined): string | undefined {
  const own = Object.hasOwn(context, "selection") ? context.selection : undefined;
  return typeof own === "string" && own !== "" ? own : inTab;
}

/** Where a preset is picked: the place, its facts, and what the window gave when it was opened. */
export type PickPlace = PlaceRequest & { place: string; onStarted?: (() => void) };

/**
 * Picks a preset of a menu or a wand: one with a Start dialog opens it; another starts at the
 * place's workspace and facts, then calls `onStarted` (the New-conversation form closes). One
 * lacking a fact is disabled where it is drawn; this does nothing for it. Both paths get the
 * selection cut to its limit once, here, and the place as the core holds it (the preset's own
 * `places` entry, not the shell's normalised form).
 */
export async function runPreset(place: PickPlace, item: PresetItem): Promise<void> {
  if (item.missing.length > 0) return;
  const picked = selectionOf(place.context, place.selection);
  const selection = picked === undefined ? undefined : cutFact("selection", picked);
  const at = corePlace(item.preset, place.place);
  const given = {
    ...(selection === undefined ? {} : { selection }),
    ...(place.file === undefined ? {} : { file: place.file }),
  };
  if (item.preset.needsDialog) {
    openStartDialog({
      workspace: place.workspace,
      place: at,
      facts: factsToSend(place.context),
      preset: item.preset,
      ...given,
      ...(place.onStarted ? { onStarted: place.onStarted } : {}),
    });
    return;
  }
  const outcome = await startPrepared(item.preset, { workspace: place.workspace, place: at, context: place.context, ...given });
  if (outcome.ok) place.onStarted?.();
}

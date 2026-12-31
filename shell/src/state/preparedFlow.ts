// Starting a prepared conversation (wiki: Prepared conversations › From click to a prefilled
// conversation, steps 2 to 5): have the core render the prompt, drop from the setup what the workspace lacks,
// `conversation.create`, prefill the draft, note what was replaced, open it with the composer
// focused. Never sends. The effects come in as `PreparedDeps` so the flow is tested without a
// socket; preparedStart.ts wires the real ones.

import type { AgentOption } from "@bindings/AgentOption";
import type { ChoicePatch } from "@bindings/ChoicePatch";
import type { ProviderOption } from "@bindings/ProviderOption";
import type { SetupField } from "@bindings/SetupField";
import type { PreparedRenderResult } from "@bindings/PreparedRenderResult";
import type { PreparedRunParams } from "@bindings/PreparedRunParams";
import { RpcFailure, codes } from "../api/rpc";
import { wireFacts, type Facts } from "./prepared";
import { prt } from "./preparedStrings";
import { workspaceHref, type Route } from "./routes";

/** What of a preset the start needs; a `PreparedPreset` and a menu entry's preset both fit. */
export interface PresetToStart {
  /** The plugin that shipped it, `own` for the person's: the `fact.plugin` fact. */
  plugin: string;
  /** The preset the core renders; absent: a conversation with an empty composer (the Settings agent). */
  id?: string;
  choice?: ChoicePatch;
}

/** Where it was clicked; a `MenuRequest` fits. */
export interface PlaceRequest {
  workspace: string;
  context: Readonly<Record<string, unknown>>;
  /** The place as the preset lists it in `places`; needed with a preset `id`. */
  place?: string;
  /** `papote.file`: the file open in the focused tab. */
  file?: string;
  /** `papote.selection`: the text selected in the open tab. */
  selection?: string;
}

/** A setup field the workspace lacked, and the value the preset asked for. */
export interface SetupReplacement {
  field: SetupField;
  value: string;
}

/** What the shell knows of the workspace's options; an undefined list is not checked. */
export interface SetupOptions {
  agents: readonly AgentOption[] | undefined;
  providers: readonly ProviderOption[] | undefined;
}

/** Whether `model` is offered by the kept provider, or by any provider when none is kept; true when the list is unknown. */
function modelOffered(model: string, providers: SetupOptions["providers"], provider: string | undefined): boolean {
  const among = provider === undefined ? providers : providers?.filter((p) => p.id === provider);
  return among === undefined || among.some((p) => p.models.some((m) => m.id === model));
}

/**
 * The preset's setup without what the workspace lacks: an agent it does not list, a provider not
 * configured, a model no provider offers (the kept provider's models, when the setup names one).
 * `approvalMode` is not part of a setup and is left out silently. `create` takes the workspace's
 * default for each field left out.
 */
export function fitSetup(choice: ChoicePatch | undefined, options: SetupOptions): { choice: ChoicePatch; replaced: SetupReplacement[] } {
  const fitted: ChoicePatch = {};
  const replaced: SetupReplacement[] = [];
  if (choice === undefined) return { choice: fitted, replaced };
  const { agents, providers } = options;
  if (choice.agent !== undefined) {
    if (agents === undefined || agents.some((a) => a.name === choice.agent)) fitted.agent = choice.agent;
    else replaced.push({ field: "agent", value: choice.agent });
  }
  if (choice.provider !== undefined) {
    if (providers === undefined || providers.some((p) => p.id === choice.provider)) fitted.provider = choice.provider;
    else replaced.push({ field: "provider", value: choice.provider });
  }
  if (choice.model !== undefined) {
    if (modelOffered(choice.model, providers, fitted.provider)) fitted.model = choice.model;
    else replaced.push({ field: "model", value: choice.model });
  }
  if (choice.effort !== undefined) fitted.effort = choice.effort;
  return { choice: fitted, replaced };
}

/** The fields of `choice` the note lists when the retry drops them all. */
function namedFields(choice: ChoicePatch): SetupReplacement[] {
  const out: SetupReplacement[] = [];
  for (const field of ["agent", "provider", "model"] as const) {
    const value = choice[field];
    if (value !== undefined) out.push({ field, value });
  }
  return out;
}

export interface PreparedDeps {
  /** The workspace's options (`conversation.choices { workspace }`); never rejects. */
  options: (workspace: string) => Promise<SetupOptions>;
  create: (workspace: string, choice: ChoicePatch) => Promise<string>;
  setDraft: (conversation: string, text: string) => void;
  setNote: (conversation: string, replaced: readonly SetupReplacement[]) => void;
  /** `prepared.render`: the core's rendering of the preset at the place. */
  render: (params: PreparedRunParams) => Promise<PreparedRenderResult>;
  /** Opens the conversation in the window's panel and asks its composer for the focus. */
  open: (conversation: string, workspace: string) => void;
}

export type PreparedOutcome =
  | { ok: true; conversation: string; replaced: SetupReplacement[] }
  /** The template failed to render: nothing was created; `message` is for a toast. */
  | { ok: false; message: string };

/** The facts of the place, with `workspace` and `plugin`, which the shell always adds. */
export function factsOf(preset: PresetToStart, request: PlaceRequest): Facts {
  return { ...request.context, workspace: request.workspace, plugin: preset.plugin };
}

/** What `prepared.render` and `prepared.start` take for `preset` at `request`, no input given (the defaults hold). */
export function runParams(preset: PresetToStart & { id: string }, request: PlaceRequest): PreparedRunParams {
  const params: PreparedRunParams = {
    workspace: request.workspace,
    preset: preset.id,
    place: request.place ?? "",
    facts: wireFacts(factsOf(preset, request)),
  };
  if (request.file !== undefined) params.file = request.file;
  if (request.selection !== undefined) params.selection = request.selection;
  return params;
}

/** A failed render in a sentence, its line named when the core knows it. */
export function failureText(failed: { line?: number; message: string }): string {
  return failed.line === undefined ? prt("failed", { message: failed.message }) : prt("failed.line", { line: failed.line, message: failed.message });
}

/**
 * Steps 2 to 5 of the flow. A failed render stops before `create`. A `-32602` from `create` (the
 * options changed since the check) is retried once with an empty setup, every named field then
 * noted as replaced. Another failure of `create` is thrown: nothing was created, no draft set.
 */
export async function runPrepared(preset: PresetToStart, request: PlaceRequest, deps: PreparedDeps): Promise<PreparedOutcome> {
  let text = "";
  if (preset.id !== undefined) {
    const rendered = await deps.render(runParams({ ...preset, id: preset.id }, request));
    if (rendered.status === "failed") return { ok: false, message: failureText(rendered) };
    text = rendered.text;
  }
  let { choice, replaced } = fitSetup(preset.choice, await deps.options(request.workspace));
  let conversation: string;
  try {
    conversation = await deps.create(request.workspace, choice);
  } catch (error) {
    if (!(error instanceof RpcFailure && error.code === codes.invalidParams)) throw error;
    replaced = [...replaced, ...namedFields(choice)];
    choice = {};
    conversation = await deps.create(request.workspace, choice);
  }
  deps.setDraft(conversation, text);
  if (replaced.length > 0) deps.setNote(conversation, replaced);
  deps.open(conversation, request.workspace);
  return { ok: true, conversation, replaced };
}

/**
 * Where the new conversation opens (wiki: Prepared conversations › Where it opens): in the
 * window's panel over what the person was looking at (`current` with `?c` set, `withCurrent`) when
 * the window shows its workspace (a tab, or a Settings page framed on it: `settingsWorkspace`, its
 * `?ws`), Home or the full conversations view; else its workspace's own address.
 */
export function preparedHref(route: Route, conversation: string, workspace: string, withCurrent: (conversation: string) => string, settingsWorkspace: string | null = null): string {
  const inPlace = route.name === "home" || route.name === "conversations" || (route.name === "workspace" && route.slug === workspace)
    || (route.name === "settings" && settingsWorkspace === workspace);
  return inPlace ? withCurrent(conversation) : workspaceHref(workspace, conversation);
}

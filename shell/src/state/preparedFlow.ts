// Starting a prepared conversation that opens unsent (wiki: Prepared conversations › Sending, a
// preset with no Start dialog): the core renders the message (`prepared.render`), the setup loses
// what the workspace lacks, `conversation.create` (with the preset, so the row says
// "prepared: name"), the draft prefilled, what was replaced noted, the conversation opened with the
// composer focused. Never sends. The effects come in as `PreparedDeps` so the flow is tested
// without a socket; preparedStart.ts wires the real ones.

import type { AgentOption } from "@bindings/AgentOption";
import type { ChoicePatch } from "@bindings/ChoicePatch";
import type { ProviderOption } from "@bindings/ProviderOption";
import type { SetupField } from "@bindings/SetupField";
import type { PreparedRenderResult, PreparedRunParams } from "../api/preparedWire";
import { RpcFailure, codes } from "../api/rpc";
import { cutPrompt, factsToSend } from "./prepared";
import { prt } from "./preparedStrings";
import { workspaceHref, type Route } from "./routes";

/** What of a preset the start needs; a `PreparedPreset` fits. */
export interface PresetToStart {
  /** The stored preset the core renders; absent: none (the Settings agent's start), its composer left empty. */
  id?: string;
  /** The plugin that shipped it, `own` for the person's. */
  plugin: string;
  /** Its label, which a failure's toast names. */
  title?: string;
  choice?: ChoicePatch;
}

/** Where it was started; a `MenuRequest` fits. */
export interface PlaceRequest {
  workspace: string;
  /** The place: one of the preset's `places`. */
  place?: string;
  context: Readonly<Record<string, unknown>>;
  /** `papote.selection`: the text selected in the open tab when started. */
  selection?: string;
  /** `papote.file`: the file open in the focused tab, relative to the workspace folder. */
  file?: string;
}

/** `prepared.render`'s params for `preset` at `request`: the facts cut to their limits (the selection is cut by its picker). */
export function runParams(preset: string, request: PlaceRequest): PreparedRunParams {
  return {
    workspace: request.workspace,
    preset,
    place: request.place ?? "",
    facts: factsToSend(request.context),
    ...(request.selection === undefined || request.selection === "" ? {} : { selection: request.selection }),
    ...(request.file === undefined || request.file === "" ? {} : { file: request.file }),
  };
}

/** A failed render, in words for a toast: the preset's title, the template's line when known. */
function renderFailure(preset: PresetToStart, failed: Extract<PreparedRenderResult, { status: "failed" }>): string {
  const title = preset.title ?? preset.id ?? "";
  return failed.line === undefined
    ? prt("renderFailed", { title, message: failed.message })
    : prt("renderFailedAt", { title, line: failed.line, message: failed.message });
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
  /** `prepared.render`: the text the composer gets. */
  render: (params: PreparedRunParams) => Promise<PreparedRenderResult>;
  /** `conversation.create`, with the stored preset it starts from when there is one. */
  create: (workspace: string, choice: ChoicePatch, preset?: string) => Promise<string>;
  setDraft: (conversation: string, text: string) => void;
  setNote: (conversation: string, replaced: readonly SetupReplacement[]) => void;
  /** Opens the conversation in the window's panel and asks its composer for the focus. */
  open: (conversation: string, workspace: string) => void;
}

export type PreparedOutcome =
  | { ok: true; conversation: string; replaced: SetupReplacement[]; cut: boolean }
  /** The core could not render the message: nothing was created; `message` is for a toast. */
  | { ok: false; message: string };

/**
 * Renders the message (a stored preset's), then creates, prefills and opens the conversation. A
 * failed render stops before `create`. A `-32602` from `create` (the options changed since the
 * check) is retried once with an empty setup, every named field then noted as replaced. Another
 * failure of `render` or `create` is thrown: nothing was created, no draft set.
 */
export async function runPrepared(preset: PresetToStart, request: PlaceRequest, deps: PreparedDeps): Promise<PreparedOutcome> {
  let text = { prompt: "", cut: false };
  if (preset.id !== undefined) {
    const rendered = await deps.render(runParams(preset.id, request));
    if (rendered.status === "failed") return { ok: false, message: renderFailure(preset, rendered) };
    text = cutPrompt(rendered.text);
  }
  const id = preset.id;
  const create = (choice: ChoicePatch) => (id === undefined ? deps.create(request.workspace, choice) : deps.create(request.workspace, choice, id));
  let { choice, replaced } = fitSetup(preset.choice, await deps.options(request.workspace));
  let conversation: string;
  try {
    conversation = await create(choice);
  } catch (error) {
    if (!(error instanceof RpcFailure && error.code === codes.invalidParams)) throw error;
    replaced = [...replaced, ...namedFields(choice)];
    choice = {};
    conversation = await create(choice);
  }
  deps.setDraft(conversation, text.prompt);
  if (replaced.length > 0) deps.setNote(conversation, replaced);
  deps.open(conversation, request.workspace);
  return { ok: true, conversation, replaced, cut: text.cut };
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

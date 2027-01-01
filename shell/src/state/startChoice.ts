// The agent chip of a form that starts a conversation (the panel's New conversation, Home's
// prompt): what it shows before anything is chosen, what the person chose, and the `choice` that
// `conversation.create` gets. Before a choice it shows what the conversation would run on: in a
// workspace the Assistant's default there (Settings › Agents, as the backend resolves it),
// outside any Papote's default. Only what differs from that is sent, so the backend applies the
// same order: the conversation's choice › the agent's default › Papote's default. Also the
// form's **Own working folder** switch, shown when a plugin of the workspace fills
// `conversation.workingFolder`.

import type { ChoicePatch } from "@bindings/ChoicePatch";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import type { WorkspaceSettings } from "@bindings/WorkspaceSettings";
import { createEffect, createSignal, on, onCleanup } from "solid-js";
import { pluginViews } from "../plugins/slots";
import { isRecord } from "../api/patch";
import { choices, listAgentDefaults, workspaceAgents } from "./choices";
import { keptRead, keptStore } from "./kept";
import { ASSISTANT, EFFORTS, applyPatch, defaults, diffPatch, fromResolved, modelOf, type Pame } from "./pame";
import { keptPlaceStore } from "./placeKept";

export interface StartChoice {
  /** The chip's values; null while they are not known yet. */
  value: () => Pame | null;
  /** Applies a change of the chip, kept in the form. */
  choose: (patch: ChoicePatch) => Promise<void>;
  /** What to send with `conversation.create`; undefined when nothing was changed. */
  patch: () => ChoicePatch | undefined;
}

/** A kept choice as stored: the four values, or undefined. Whether they are still offered is checked at use. */
export function readPame(v: unknown): Pame | undefined {
  if (!isRecord(v)) return undefined;
  const { agent, provider, model, effort } = v;
  if (typeof agent !== "string" || typeof provider !== "string" || typeof model !== "string") return undefined;
  const level = EFFORTS.find((e) => e === effort);
  if (effort !== null && level === undefined) return undefined;
  return { agent, provider, model, effort: level ?? null };
}

/** The chip's choice, per form (`form`) and the workspace it starts in (Home: none), on this machine. */
const keptChoice = keptPlaceStore<Pame | null>("dock.start.choice", null, readPame);

/**
 * A kept choice still valid: its provider offers its model, its agent is offered in `workspace`
 * (or that workspace's list is not known yet); else null, and the default shows.
 */
export function stillOffered(value: Pame | null, workspace: string | null): Pame | null {
  const options = choices.options;
  if (value === null || options === null || modelOf(options, value.provider, value.model) === undefined) return null;
  if (value.agent === ASSISTANT || workspace === null) return value;
  const listed = workspaceAgents[workspace];
  return listed === undefined || listed.some((a) => a.name === value.agent) ? value : null;
}

/**
 * Call in a component: `where` is the workspace the form starts in, null outside any. `form` names
 * the form, so each keeps its own choice per workspace across reloads; none: nothing is kept.
 */
export function createStartChoice(where: () => string | null, form?: string): StartChoice {
  const [memory, setMemory] = createSignal<Pame | null>(null);
  const chosen = (): Pame | null => (form === undefined ? memory() : stillOffered(keptChoice.get(where(), form), where()));
  const setChosen = (value: Pame) => { if (form === undefined) setMemory(value); else keptChoice.set(where(), value, form); };
  /** The Assistant's resolved default in a workspace, with the workspace it is of. */
  const [resolved, setResolved] = createSignal<{ workspace: string; value: Pame | null } | null>(null);

  createEffect(on(where, (workspace) => {
    if (workspace === null) return;
    let live = true;
    onCleanup(() => { live = false; });
    listAgentDefaults(workspace).then(
      (agents) => {
        const row = agents.find((a) => a.name === ASSISTANT);
        if (live) setResolved({ workspace, value: row ? fromResolved(ASSISTANT, row.resolved) : null });
      },
      // Without the list, the chip shows Papote's default: the backend still applies the
      // workspace's default when nothing is chosen.
      () => { if (live) setResolved({ workspace, value: null }); },
    );
  }));

  /** What the conversation runs on without a choice; null while the workspace's is loading. */
  const base = (): Pame | null => {
    const workspace = where();
    if (workspace === null) return defaults(choices.options);
    const r = resolved();
    if (r === null || r.workspace !== workspace) return null;
    return r.value ?? defaults(choices.options);
  };
  const value = (): Pame | null => {
    const v = chosen() ?? base();
    if (v === null) return null;
    // Outside a workspace the agent is the Assistant, whatever was chosen in one.
    return where() === null && v.agent !== ASSISTANT ? { ...v, agent: ASSISTANT } : v;
  };
  return {
    value,
    choose: (patch) => {
      const v = value();
      if (v !== null) setChosen(applyPatch(choices.options, v, patch));
      return Promise.resolve();
    },
    patch: () => {
      const b = base();
      const v = value();
      return b !== null && v !== null ? diffPatch(b, v) : undefined;
    },
  };
}

/**
 * Whether an added plugin of the workspace fills `conversation.workingFolder` (Git, with a
 * worktree): only then does the form offer **Own working folder**. A plugin not added lists no entry.
 */
export function fillsWorkingFolder(snapshot: PluginsSnapshot | undefined): boolean {
  return snapshot !== undefined && pluginViews(snapshot).some((p) => (p.workingFolder?.length ?? 0) > 0);
}

/** The Own working folder switch as the person set it, per workspace; null: its default. */
const ownFolderKept = keptStore<boolean | null>("dock.start.ownFolder", null, keptRead.boolean, { scope: "workspace" });

export interface OwnFolderChoice {
  /** Whether the switch shows: the workspace has a filler. */
  offered: () => boolean;
  /** The workspace's setting `ownWorkingFolderByDefault`; null while it is not known. */
  byDefault: () => boolean | null;
  /** The switch: the person's choice, else the workspace's default. */
  on: () => boolean;
  set: (on: boolean) => void;
  /** What `conversation.create` gets as `ownWorkingFolder`: undefined when not offered, or nothing is known (the core then applies its setting). */
  value: () => boolean | undefined;
}

/**
 * The **Own working folder** switch of the new-conversation form (wiki: Git plugin › Whether a
 * conversation gets one): from the workspace's plugins and settings. The person's choice holds in
 * the workspace it was made in, kept across reloads; another workspace shows its own, or its default.
 */
export function createOwnFolderChoice(
  where: () => string | null,
  plugins: () => PluginsSnapshot | undefined,
  settings: () => WorkspaceSettings | undefined,
): OwnFolderChoice {
  /** The person's choice in the workspace it was made in (kept per workspace); null: none. */
  const chosen = (): boolean | null => {
    const workspace = where();
    return workspace === null ? null : ownFolderKept.get(workspace);
  };
  const setPicked = ({ workspace, on }: { workspace: string | null; on: boolean }) => {
    if (workspace !== null) ownFolderKept.set(workspace, on);
  };
  const offered = () => where() !== null && fillsWorkingFolder(plugins());
  const byDefault = () => settings()?.ownWorkingFolderByDefault ?? null;
  const isOn = () => chosen() ?? byDefault() ?? false;
  return {
    offered,
    byDefault,
    on: isOn,
    set: (value) => { setPicked({ workspace: where(), on: value }); },
    value: () => (offered() ? (chosen() ?? byDefault() ?? undefined) : undefined),
  };
}

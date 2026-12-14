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
import { choices, listAgentDefaults } from "./choices";
import { ASSISTANT, applyPatch, defaults, diffPatch, fromResolved, type Pame } from "./pame";

export interface StartChoice {
  /** The chip's values; null while they are not known yet. */
  value: () => Pame | null;
  /** Applies a change of the chip, kept in the form. */
  choose: (patch: ChoicePatch) => Promise<void>;
  /** What to send with `conversation.create`; undefined when nothing was changed. */
  patch: () => ChoicePatch | undefined;
}

/** Call in a component: `where` is the workspace the form starts in, null outside any. */
export function createStartChoice(where: () => string | null): StartChoice {
  const [chosen, setChosen] = createSignal<Pame | null>(null);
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
 * conversation gets one): from the workspace's plugins and settings. A change of workspace
 * forgets the person's choice: the switch shows the new workspace's default.
 */
export function createOwnFolderChoice(
  where: () => string | null,
  plugins: () => PluginsSnapshot | undefined,
  settings: () => WorkspaceSettings | undefined,
): OwnFolderChoice {
  /** The person's choice, with the workspace it was made in: it holds there only. */
  const [picked, setPicked] = createSignal<{ workspace: string | null; on: boolean } | null>(null);
  const chosen = (): boolean | null => {
    const p = picked();
    return p !== null && p.workspace === where() ? p.on : null;
  };
  const offered = () => where() !== null && fillsWorkingFolder(plugins());
  const byDefault = () => settings()?.ownWorkingFolderByDefault ?? null;
  const isOn = () => chosen() ?? byDefault() ?? false;
  return {
    offered,
    byDefault,
    on: isOn,
    set: (value) => setPicked({ workspace: where(), on: value }),
    value: () => (offered() ? (chosen() ?? byDefault() ?? undefined) : undefined),
  };
}

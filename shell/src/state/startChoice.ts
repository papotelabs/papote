// The agent chip of a form that starts a conversation (the panel's New conversation, Home's
// prompt): what it shows before anything is chosen, what the person chose, and the `choice` that
// `conversation.create` gets. Before a choice it shows what the conversation would run on: in a
// workspace the Assistant's default there (Settings › Agents, as the backend resolves it),
// outside any Papote's default. Only what differs from that is sent, so the backend applies the
// same order: the conversation's choice › the agent's default › Papote's default.

import type { ChoicePatch } from "@bindings/ChoicePatch";
import { createEffect, createSignal, on, onCleanup } from "solid-js";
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

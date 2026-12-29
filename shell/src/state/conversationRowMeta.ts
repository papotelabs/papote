// The conversation list row's subtitle (Dock.tsx): the agent, the model, the effort, the approval
// level and, for a conversation working in a folder of its own, that folder's label (the branch
// the Git plugin names), as one line joined by " · ". Each is the value in force, never the word
// "default": a model left to the provider by the run that named it (pame.ts `shownModel`), the
// approval level by its name. Pure: the levels' names come in as `levelName` (state/levels.ts).

import type { AgentOption } from "@bindings/AgentOption";
import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import type { Conversation } from "@bindings/Conversation";
import { agentLabel, chipEffort, effortLabel, shownModel } from "./pame";

/** What the subtitle reads of a conversation. */
export type RowMetaSource = Pick<Conversation, "agent" | "provider" | "model" | "effort" | "approvalMode" | "workingFolder" | "outsideSession">;
/** The agents a row's agent is named from: its workspace's (choices.ts `agentsOf`), else the global list. */
type Agents = readonly AgentOption[] | undefined;

/**
 * The subtitle's parts, in order. An effort not set shows the level the model then runs at (its
 * `defaultEffort`); it is left out when that is not known either, or the model takes none.
 */
export function rowMetaParts(c: RowMetaSource, options: ChoiceOptions | null, levelName: (id: string) => string, agents: Agents = options?.agents): string[] {
  const parts = [agentLabel(c.agent, agents), shownModel(options, c)];
  const effort = chipEffort(options, c);
  if (effort !== null) parts.push(effortLabel(effort));
  parts.push(levelName(c.approvalMode));
  const folder = c.workingFolder;
  if (folder !== undefined) parts.push(folder.label.trim() || folder.path);
  return parts;
}

/** The subtitle as one line, " · " between its parts. */
export function rowMeta(c: RowMetaSource, options: ChoiceOptions | null, levelName: (id: string) => string, agents: Agents = options?.agents): string {
  return rowMetaParts(c, options, levelName, agents).join(" · ");
}

// The words of a reply's instructions (ui/dock/PromptSourcesButton.tsx): which files a model call
// was given and what changed from the call before. English catalogue, as turnStrings.ts.

import type { AgentOrigin } from "@bindings/AgentOrigin";
import type { PromptSourceKind } from "@bindings/PromptSourceKind";
import { catalogue } from "./catalog";

const EN = {
  "button": "Instructions",
  "button.changed": "Instructions changed",
  "button.title": "The instruction files this model call was given",
  "button.changedTitle": "This model call was given other instructions than the one before",
  "popover": "Instructions of this model call",
  "files": "Files given to this call",
  "files.none": "No instruction file: only the parts Papote writes.",
  "changes": "Changed since the call before",
  "changes.generated": "No file changed: the parts Papote writes (workspace, plugins, links) did.",
  "change.added": "Added",
  "change.removed": "Removed",
  "change.changed": "Changed",
  "change.was": "was {fingerprint}",
  "whole": "Whole text sent",
  "fingerprint.title": "Git blob id {fingerprint}: git log --all --find-object={fingerprint}",
  "copy": "Copy the fingerprint",
  "see": "See the text sent",
  "see.whole": "See the whole instructions sent",
  "see.failed": "The text sent could not be opened: {message}",
  "toast.from": "Papote",
  "kind.rules": "Papote's rules",
  "kind.permissions": "Permissions",
  "kind.workspaceInstructions": "Workspace instructions",
  "kind.agent": "Agent file",
  "origin.papote": "Papote built-in",
  "origin.workspace": "This workspace",
  "origin.plugin": "Plugin {plugin}",
} as const;

export type PromptStringKey = keyof typeof EN;

const words = catalogue(EN);
/** The text of `key`, its `{name}` placeholders filled from `values`. */
export const pst = words.t;

/** "Workspace instructions", "Agent file"…: what part of the instructions a file is. */
export function kindText(kind: PromptSourceKind): string {
  return pst(`kind.${kind}`);
}

/** "Papote built-in", "This workspace", "Plugin git": where a file comes from. */
export function originText(origin: AgentOrigin): string {
  return origin.kind === "plugin" ? pst("origin.plugin", { plugin: origin.plugin }) : pst(`origin.${origin.kind}`);
}

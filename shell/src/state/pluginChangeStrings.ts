// The words of a change to a workspace's plugins (add, remove, revoke, reload, grant), by key, in
// one place (the shell has no i18n layer yet: wiki, UI component guidelines, "What exists"): why
// a change failed, what a plugin is granted and what it lends. Plugin and workspace names are
// shown as they are. `rpcErrorWords` holds the failures every such change shares.

import { RpcFailure, codes } from "../api/rpc";
import { catalogue } from "./catalog";

const EN = {
  // Failures every change shares
  "rpc.busy": "Another change to {workspace}'s plugins is under way. Try again in a moment.",
  "rpc.refused": "Papote refused the request: {message}",
  "rpc.disconnected": "Not connected to Papote's backend. Try again once it is back.",
  "rpc.other": "Something went wrong.",
  // Adding and removing
  "change.cannotAdd": "{plugin} cannot be added to {workspace}.",
  "change.cannotRemove": "{plugin} cannot be removed from {workspace}.",
  "notFound.unknownPlugin": "{plugin} is not among the plugins found in this Papote.",
  "notFound.notAdded": "{plugin} is not added to {workspace}.",
  "notFound.unknownWorkspace": "The workspace {workspace} is no longer found.",
  "notFound.unknownCard": "This card is no longer found: its conversation may have been deleted.",
  "notFound.unknownConversation": "This conversation is no longer found.",
  "notFound.outputRemoved": "This output was removed: saved command outputs are kept for a limited time, see Settings › Workspace › Limits › Commands.",
  "unavailable.unavailable": "{plugin} could not be started: its plugin.json was refused or its process did not start.",
  "unavailable.timeout": "{plugin} did not answer in time.",
  "unavailable.protocol": "{plugin} answered in a way Papote could not read.",
  // A refusal of the plugin rules; the plugin asked for is "it" in its own sentence
  "refusal.it": "it",
  "refusal.alreadyAdded": "{plugin} is already added to {workspace}.",
  "refusal.changed": "{plugin} changed since this confirmation was shown. Look at what it asks for now, then confirm again.",
  "refusal.requirement": "{plugin} cannot be added to {workspace}: {why}",
  "refusal.conflict": "{plugin} cannot be added to {workspace}: {who} conflicts with {other}.",
  "refusal.requiredBy": "{plugin} cannot be removed from {workspace}: {why}",
  "requirement.wrongVersion": "{who} needs {required} {wanted}, but {found} is found.",
  "requirement.missing": "{who} needs {required} {range}, which is not among the plugins found in this Papote.",
  "requirement.unreadableRange": "{who} asks for {required} at “{range}”, a version range Papote cannot read.",
  // "It asks for": the rows and their notes
  "grant.files": "Folders",
  "grant.programs": "Runs",
  "grant.network": "Network",
  "grant.embed": "Embeds",
  "grant.secrets": "Secrets",
  "grant.read": "read",
  "grant.write": "read and write",
  "grant.cache": "cache",
  "grant.detect": "if the workspace uses it",
  "grant.none": "none",
  "grant.noPrograms": "no programs",
  "grant.noNetwork": "no network",
  "grant.noSecrets": "no secrets",
  // "It lends"
  "lends.named": "{slot} “{name}”",
  "lends.agents": "agents",
  "lends.noAgents": "no agents",
  // Taking an entry out of a grant
  "revoke.changed": "{plugin}'s grant changed since this page showed it. The list is read again: look at it, then revoke again.",
  "revoke.failed": "{plugin}'s grant could not be changed.",
} as const;

export type PluginChangeKey = keyof typeof EN;

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export const pc = catalogue(EN).t;

/**
 * The words of a failure every change to `workspace`'s plugins shares: another change under way,
 * the request refused, not connected; null for a failure the change says in its own words.
 */
export function rpcErrorWords(error: RpcFailure, workspace: string): string | null {
  switch (error.code) {
    case codes.busy:
      return pc("rpc.busy", { workspace });
    case codes.invalidParams:
      return pc("rpc.refused", { message: error.message });
    case codes.disconnected:
      return pc("rpc.disconnected");
  }
  return null;
}

/** What is said of an error that is no `RpcFailure`: its own message, else that something went wrong. */
export function plainErrorWords(error: unknown): string {
  return error instanceof Error && error.message !== "" ? error.message : pc("rpc.other");
}

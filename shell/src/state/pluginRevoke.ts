// Taking one entry out of a plugin's grant (`plugin.revoke`; wiki: Plugin sandbox › Grants and
// recorded paths). Pure where it can be: the payload of each kind of entry, and a failure as a
// sentence. The call itself is the last function.

import type { HostCapability } from "@bindings/HostCapability";
import type { PluginPermissions } from "@bindings/PluginPermissions";
import { RpcFailure, codes } from "../api/rpc";
import { readNotFound } from "../api/errorData";
import { connection } from "./client";
import { isHostCapability } from "./hostLines";

/** One entry of a grant, by the row it is in (`PermissionRow.key`) and its value as the grant has it. */
export interface RevokeTarget {
  /** `network`, `files.read`, `files.write`, `files.cache`, `programs.always`, `programs.detect`, `embed`, `host`, `secret:<id>`. */
  key: string;
  /** The entry as written: a path, address, program entry, host capability or secret id. */
  value: string;
}

/** A grant with nothing in it: the base every payload starts from. */
function emptyPermissions(): PluginPermissions {
  return {
    files: { read: [], write: [], cache: [] },
    programs: { always: [], detect: [] },
    network: [],
    embed: [],
    secrets: [],
    host: [],
  };
}

/**
 * The `permissions` of a `plugin.revoke` call taking `target` only, every other list empty;
 * `null` for a key the grant has no such part of. A secret is sent as its id, with the label and
 * description of the grant's entry (the server matches by id).
 */
export function revokePayload(target: RevokeTarget, grant: PluginPermissions): PluginPermissions | null {
  const out = emptyPermissions();
  const { key, value } = target;
  if (key.startsWith("secret:")) {
    const held = grant.secrets.find((s) => s.id === value);
    out.secrets = [held ? { ...held } : { id: value, label: "", description: "" }];
    return out;
  }
  switch (key) {
    case "network":
      out.network = [value];
      return out;
    case "embed":
      out.embed = [value];
      return out;
    case "files.read":
      out.files.read = [value];
      return out;
    case "files.write":
      out.files.write = [value];
      return out;
    case "files.cache":
      out.files.cache = [value];
      return out;
    case "programs.always":
      out.programs.always = [value];
      return out;
    case "programs.detect":
      out.programs.detect = [value];
      return out;
    case "host":
      if (!isHostCapability(value)) return null;
      out.host = [value satisfies HostCapability];
      return out;
  }
  return null;
}

/** The host capabilities of a grant a row lists, in the row's order (the row shows their words). */
export function hostValues(grant: PluginPermissions): HostCapability[] {
  return ((grant.host as HostCapability[] | undefined) ?? []).filter(isHostCapability);
}

/** Why a revoke failed, as a sentence; `plugin` and `workspace` are display names. */
export function revokeErrorText(error: unknown, plugin: string, workspace: string): string {
  if (!(error instanceof RpcFailure)) {
    return error instanceof Error && error.message !== "" ? error.message : "Something went wrong.";
  }
  switch (error.code) {
    case codes.conflict:
      return `${plugin}'s grant changed since this page showed it. The list is read again: look at it, then revoke again.`;
    case codes.busy:
      return `Another change to ${workspace}'s plugins is under way. Try again in a moment.`;
    case codes.notFound: {
      const reason = readNotFound(error.data);
      if (reason === "not-added") return `${plugin} is not added to ${workspace}.`;
      if (reason === "unknown-workspace") return `The workspace ${workspace} is no longer found.`;
      return error.message || `${plugin}'s grant could not be changed.`;
    }
    case codes.invalidParams:
      return `Papote refused the request: ${error.message}`;
    case codes.disconnected:
      return "Not connected to Papote's backend. Try again once it is back.";
  }
  return error.message || `${plugin}'s grant could not be changed.`;
}

/** Takes `permissions` out of `plugin`'s grant in `workspace`; true when the server restarted the plugin. */
export async function revokeGrant(workspace: string, plugin: string, permissions: PluginPermissions): Promise<boolean> {
  const result = await connection.request("plugin.revoke", { workspace, plugin, permissions });
  return result.restarted;
}

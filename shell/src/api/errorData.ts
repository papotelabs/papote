// The `data` of the server's errors, typed from the Rust types (bindings/, by ts-rs) and read at
// runtime: what comes off the wire is untrusted, so each reader checks every field it returns and
// answers `null` for anything that is not the shape it names (an older or newer server, a bug).
//
// - `-32001` → NotFoundData `{ reason }`
// - `-32002` from plugin.add / addPlan / remove → ChangeRefusalData, tagged by `reason`
// - `-32002` on an ended conversation (a send, an image) → ConflictData `{ reason: "ended" }`
// - `-32002` on an automation approved or run with a stale hash → ConflictData `{ reason: "changed-since-shown" }`
// - `-32602` of `workspace.create` about one field → WorkspaceCreateFieldData `{ field }`
// - `-32005` → PluginUnavailableData `{ reason }`
// - `-32006` → PluginErrorData `{ code, message }`

import type { ChangeRefusalData } from "@bindings/ChangeRefusalData";
import type { ConflictReason } from "@bindings/ConflictReason";
import type { NotFoundReason } from "@bindings/NotFoundReason";
import type { PluginErrorData } from "@bindings/PluginErrorData";
import type { PluginRef } from "@bindings/PluginRef";
import type { RequirementFault } from "@bindings/RequirementFault";
import type { UnavailableReason } from "@bindings/UnavailableReason";
import type { WorkspaceCreateField } from "@bindings/WorkspaceCreateField";
import type { WorkspaceCreateFieldData } from "@bindings/WorkspaceCreateFieldData";
import type { WorkspaceDeleteRefusalData } from "@bindings/WorkspaceDeleteRefusalData";
import { isRecord, membersOf } from "./json";
import { RpcFailure, codes } from "./rpc";

/** Longest id, name, range or version kept from an error's data; longer is cut. */
export const MAX_TEXT = 200;
/** Most plugins a refusal's list keeps. */
export const MAX_REFS = 20;

// Each list names every member of its union: a reason the server adds fails to compile here.
const NOT_FOUND = membersOf<NotFoundReason>({
  "unknown-workspace": true,
  "unknown-conversation": true,
  "unknown-turn": true,
  "unknown-card": true,
  "unknown-plugin": true,
  "not-added": true,
  "undeclared": true,
  "unknown-output": true,
  "unknown-attachment": true,
  "unknown-level": true,
  "output-removed": true,
  "unknown-mcp-link": true,
  "unknown-account": true,
});
const UNAVAILABLE = membersOf<UnavailableReason>({ unavailable: true, timeout: true, protocol: true });
const CONFLICT = membersOf<ConflictReason>({ ended: true, "changed-since-shown": true });
const CREATE_FIELDS = membersOf<WorkspaceCreateField>({ name: true, folder: true });

export function text(value: unknown): string | null {
  return typeof value === "string" ? value.slice(0, MAX_TEXT) : null;
}

function oneOf<T extends string>(list: readonly T[], value: unknown): T | null {
  return list.find((x) => x === value) ?? null;
}

/** `{ id, name? }`, with a non-empty id; a blank or non-string name is dropped. */
export function readRef(value: unknown): PluginRef | null {
  if (!isRecord(value)) return null;
  const id = text(value.id);
  if (id === null || id === "") return null;
  const name = text(value.name)?.trim();
  return name ? { id, name } : { id };
}

function readRefs(value: unknown): PluginRef[] | null {
  if (!Array.isArray(value)) return null;
  const refs: PluginRef[] = [];
  for (const v of value.slice(0, MAX_REFS)) {
    const r = readRef(v);
    if (r === null) return null;
    refs.push(r);
  }
  return refs;
}

function readIds(value: unknown): string[] {
  if (!Array.isArray(value)) return [];
  return value.slice(0, MAX_REFS).flatMap((v) => {
    const t = text(v);
    return t === null ? [] : [t];
  });
}

export function readFault(value: unknown): RequirementFault | null {
  if (!isRecord(value)) return null;
  switch (value.kind) {
    case "missing":
      return { kind: "missing" };
    case "unreadable-range":
      return { kind: "unreadable-range" };
    case "wrong-version": {
      const found = text(value.found);
      const wanted = text(value.wanted);
      return found !== null && wanted !== null ? { kind: "wrong-version", found, wanted } : null;
    }
  }
  return null;
}

/** A `-32002` refusal's data, or `null` when it is not one of the known rules in full. */
export function readRefusal(data: unknown): ChangeRefusalData | null {
  if (!isRecord(data)) return null;
  const plugin = readRef(data.plugin);
  if (plugin === null) return null;
  const plugins = readIds(data.plugins);
  switch (data.reason) {
    case "already-added":
      return { reason: "already-added", plugin, plugins };
    case "changed":
      return { reason: "changed", plugin, plugins };
    case "requirement": {
      const requires = readRef(data.requires);
      const range = text(data.range);
      const cause = readFault(data.cause);
      if (requires === null || range === null || cause === null) return null;
      return { reason: "requirement", plugin, requires, range, cause, plugins };
    }
    case "conflict": {
      const other = readRef(data.with);
      return other === null ? null : { reason: "conflict", plugin, with: other, plugins };
    }
    case "required-by": {
      const by = readRefs(data.by);
      return by === null ? null : { reason: "required-by", plugin, by, plugins };
    }
  }
  return null;
}

/** A `-32001`'s reason, or `null`. */
export function readNotFound(data: unknown): NotFoundReason | null {
  return isRecord(data) ? oneOf(NOT_FOUND, data.reason) : null;
}

/**
 * Why a `-32002` was refused when it says (ConflictData: `ended`, the conversation has ended;
 * `changed-since-shown`, an automation is no longer the one the panel showed); null for another conflict.
 */
export function conflictReason(error: unknown): ConflictReason | null {
  if (!(error instanceof RpcFailure) || error.code !== codes.conflict || !isRecord(error.data)) return null;
  return oneOf(CONFLICT, error.data.reason);
}

/** A `-32005`'s reason, or `null`. */
export function readUnavailable(data: unknown): UnavailableReason | null {
  return isRecord(data) ? oneOf(UNAVAILABLE, data.reason) : null;
}

/** A `-32006`'s data (the plugin handler's own error), or `null`. */
export function readPluginError(data: unknown): PluginErrorData | null {
  if (!isRecord(data) || typeof data.code !== "number" || !Number.isFinite(data.code)) return null;
  const message = typeof data.message === "string" ? data.message.slice(0, 2000) : null;
  return message === null ? null : { code: data.code, message };
}

/** Whether `error` is the `-32002` refusal of a stale plan (`reason: "changed"`). */
export function isPlanChanged(error: unknown): boolean {
  return error instanceof RpcFailure && error.code === codes.conflict && readRefusal(error.data)?.reason === "changed";
}

/**
 * The field a `-32602` of `workspace.create` refused (WorkspaceCreateFieldData: `name` or
 * `folder`), for the dialog to say it under that field; `null` for a refusal that names no field,
 * or any other error.
 */
export function workspaceCreateField(error: unknown): WorkspaceCreateFieldData | null {
  if (!(error instanceof RpcFailure) || error.code !== codes.invalidParams || !isRecord(error.data)) return null;
  const field = oneOf(CREATE_FIELDS, error.data.field);
  return field === null ? null : { field };
}

/**
 * A `-32002` of `workspace.delete`: the conversations still running there, or the trash refusing
 * its folder (the message capped, as text); `null` for anything else.
 */
export function readWorkspaceDeleteRefusal(data: unknown): WorkspaceDeleteRefusalData | null {
  if (!isRecord(data)) return null;
  if (data.reason === "running") return { reason: "running", conversations: readIds(data.conversations).filter((id) => id !== "") };
  if (data.reason === "folder" && typeof data.message === "string") return { reason: "folder", message: data.message.slice(0, 2000) };
  return null;
}

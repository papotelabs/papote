// The `data` of a `-32002` of `plugin.installPlan`, `plugin.sourcePlan`, `plugin.install`,
// `plugin.undoInstall` and `plugin.uninstall` (InstallRefusalData: a rule's InstallRefusal, the
// package's PackageRefusal or a source's SourcePlanRefusal, all tagged by `reason`), read
// at runtime: what comes off the wire is untrusted, so each field is checked and anything
// else reads as `null`.

import type { InstallProblem } from "@bindings/InstallProblem";
import type { InstallRefusalData } from "@bindings/InstallRefusalData";
import type { SourcePlanRefusal } from "@bindings/SourcePlanRefusal";
import type { UnsafeEntry } from "@bindings/UnsafeEntry";
import { MAX_REFS, readFault, readRef, text } from "./errorData";
import { isRecord } from "./json";
import { RpcFailure, codes } from "./rpc";

const UNSAFE: readonly UnsafeEntry[] = ["outside", "link", "device", "bad-name", "duplicate"];

function num(value: unknown): number | null {
  return typeof value === "number" && Number.isFinite(value) ? value : null;
}

/** One blocking problem of a plan or a refusal, or `null`. */
export function readInstallProblem(value: unknown): InstallProblem | null {
  if (!isRecord(value)) return null;
  // The one problem with no range: a local folder already holds the plugin's id.
  if (value.kind === "local-copy") {
    const plugin = readRef(value.plugin);
    const folder = text(value.folder);
    return plugin === null || folder === null ? null : { kind: "local-copy", plugin, folder };
  }
  const range = text(value.range);
  if (range === null) return null;
  switch (value.kind) {
    case "incompatible": {
      const papote = text(value.papote);
      return papote === null ? null : { kind: "incompatible", papote, range };
    }
    case "unreadable-papote-range":
      return { kind: "unreadable-papote-range", range };
    case "requirement": {
      const requires = readRef(value.requires);
      const cause = readFault(value.cause);
      return requires === null || cause === null ? null : { kind: "requirement", requires, range, cause };
    }
    case "breaks-dependent": {
      const plugin = readRef(value.plugin);
      return plugin === null ? null : { kind: "breaks-dependent", plugin, range };
    }
  }
  return null;
}

function readProblems(value: unknown): InstallProblem[] {
  if (!Array.isArray(value)) return [];
  return value.slice(0, MAX_REFS).flatMap((v) => {
    const p = readInstallProblem(v);
    return p === null ? [] : [p];
  });
}

function readStrings(value: unknown): string[] {
  if (!Array.isArray(value)) return [];
  return value.slice(0, MAX_REFS).flatMap((v) => {
    const s = text(v);
    return s === null || s === "" ? [] : [s];
  });
}

/** An install refusal's data, or `null` when it is not one of the known reasons in full. */
export function readInstallRefusal(data: unknown): InstallRefusalData | null {
  if (!isRecord(data)) return null;
  const plugin = text(data.plugin) ?? "";
  switch (data.reason) {
    case "no-manifest":
      return { reason: "no-manifest" };
    case "plan-expired":
      return { reason: "plan-expired" };
    case "not-found":
    case "not-a-package": {
      const path = text(data.path);
      return path === null ? null : { reason: data.reason, path };
    }
    case "bad-zip":
    case "manifest":
    case "unreadable": {
      const message = text(data.message);
      return message === null ? null : { reason: data.reason, message };
    }
    case "unsafe-entry": {
      const entry = text(data.entry);
      const kind = UNSAFE.find((k) => k === data.kind);
      return entry === null || kind === undefined ? null : { reason: "unsafe-entry", entry, kind };
    }
    case "too-large":
    case "too-many-entries": {
      const limit = num(data.limit);
      return limit === null ? null : { reason: data.reason, limit };
    }
    case "not-built":
      return data.mode === "develop" || data.mode === "copy" ? { reason: "not-built", mode: data.mode } : null;
    case "problems":
      return { reason: "problems", plugin, problems: readProblems(data.problems) };
    case "changed":
    case "not-installed":
    case "no-previous":
      return { reason: data.reason, plugin };
    case "undo-breaks": {
      const version = text(data.version);
      return version === null ? null : { reason: "undo-breaks", plugin, version, problems: readProblems(data.problems) };
    }
    case "in-use":
      return { reason: "in-use", plugin, workspaces: readStrings(data.workspaces) };
  }
  return readSourceRefusal(data);
}

/** A refusal of `plugin.sourcePlan` that only a source gives (SourcePlanRefusal), or `null`. */
function readSourceRefusal(data: Record<string, unknown>): SourcePlanRefusal | null {
  const source = text(data.source);
  switch (data.reason) {
    case "source-off":
    case "source-not-configured":
      return source === null ? null : { reason: data.reason, source };
    case "source-unreachable":
    case "source-expired":
    case "source-untrusted": {
      const message = text(data.message);
      return source === null || message === null ? null : { reason: data.reason, source, message };
    }
    case "not-offered": {
      const plugin = text(data.plugin);
      const version = data.version === null || data.version === undefined ? null : text(data.version);
      return source === null || plugin === null ? null : { reason: "not-offered", source, plugin, version };
    }
    case "yanked": {
      const plugin = text(data.plugin);
      const version = text(data.version);
      return source === null || plugin === null || version === null ? null : { reason: "yanked", source, plugin, version };
    }
    case "package-mismatch": {
      const expected = text(data.expected);
      const found = text(data.found);
      return expected === null || found === null ? null : { reason: "package-mismatch", expected, found };
    }
  }
  return null;
}

/** The refusal an error carries: a `-32002` whose data reads as an install refusal; else `null`. */
export function installRefusalOf(error: unknown): InstallRefusalData | null {
  return error instanceof RpcFailure && error.code === codes.conflict ? readInstallRefusal(error.data) : null;
}

// The plugin sources' methods (wiki: Updates and distribution › Sources and the remote catalogue,
// "As built" step 1) and the `data` of their `-32002` refusal, a SourceRefusal tagged by `reason`,
// read at runtime: what comes off the wire is untrusted, so each field is checked and anything
// else reads as `null`. `plugin.sourcesChanged {}` follows every change, to every connection.

import type { PluginAssetResult } from "@bindings/PluginAssetResult";
import type { PluginRemoteListParams } from "@bindings/PluginRemoteListParams";
import type { PluginRemoteListResult } from "@bindings/PluginRemoteListResult";
import type { PluginRemoteLogoParams } from "@bindings/PluginRemoteLogoParams";
import type { PluginSourceCheckParams } from "@bindings/PluginSourceCheckParams";
import type { PluginSourceCheckResult } from "@bindings/PluginSourceCheckResult";
import type { PluginSourceAddParams } from "@bindings/PluginSourceAddParams";
import type { PluginSourceMoveParams } from "@bindings/PluginSourceMoveParams";
import type { PluginSourceMoveResult } from "@bindings/PluginSourceMoveResult";
import type { PluginSourceProbeParams } from "@bindings/PluginSourceProbeParams";
import type { PluginSourceProbeResult } from "@bindings/PluginSourceProbeResult";
import type { PluginSourceReloadParams } from "@bindings/PluginSourceReloadParams";
import type { PluginSourceReloadResult } from "@bindings/PluginSourceReloadResult";
import type { PluginSourceRemoveParams } from "@bindings/PluginSourceRemoveParams";
import type { PluginSourceRemoveResult } from "@bindings/PluginSourceRemoveResult";
import type { PluginSourceUpdateParams } from "@bindings/PluginSourceUpdateParams";
import type { PluginSourcesResult } from "@bindings/PluginSourcesResult";
import type { PluginUpdateSettings } from "@bindings/PluginUpdateSettings";
import type { PluginUpdateSettingsParams } from "@bindings/PluginUpdateSettingsParams";
import type { PluginUpdatesParams } from "@bindings/PluginUpdatesParams";
import type { PluginUpdatesResult } from "@bindings/PluginUpdatesResult";
import type { SourceRefusal } from "@bindings/SourceRefusal";
import type { SourceView } from "@bindings/SourceView";
import { text } from "./errorData";
import { isRecord } from "./patch";
import { RpcFailure, codes } from "./rpc";

/** The sources' methods, merged into `Methods`. All instance-wide. */
export interface SourceMethods {
  /** Every source in priority order, and the plugin update settings. */
  "plugin.sources": { params: Record<string, never>; result: PluginSourcesResult };
  /** Checks one source now, or every enabled one (Check now); `{}` at once, each end a `plugin.sourcesChanged`. */
  "plugin.sourceCheck": { params: PluginSourceCheckParams; result: PluginSourceCheckResult };
  /** On or off, channel, name or badge; the address and the root never change. */
  "plugin.sourceUpdate": { params: PluginSourceUpdateParams; result: SourceView };
  /** Moves a source just before another, or last (`before: null`). */
  "plugin.sourceMove": { params: PluginSourceMoveParams; result: PluginSourceMoveResult };
  /** Forgets a source; its installed plugins stay. Refused `built-in` for the Papote catalogue. */
  "plugin.sourceRemove": { params: PluginSourceRemoveParams; result: PluginSourceRemoveResult };
  /** Reads a local folder source again (its plugins, new ones too); what is new beyond the grants waits for `plugin.grantNew`. */
  "plugin.sourceReload": { params: PluginSourceReloadParams; result: PluginSourceReloadResult };
  /** Reads a repository's root and how the repository verifies against it; nothing is saved. */
  "plugin.sourceProbe": { params: PluginSourceProbeParams; result: PluginSourceProbeResult };
  /** Saves a new source, its root read again; then `plugin.sourcesChanged` and a first check. */
  "plugin.sourceAdd": { params: PluginSourceAddParams; result: SourceView };
  /** The instance-wide update policy and when to check. */
  "plugin.updateSettings": { params: PluginUpdateSettingsParams; result: PluginUpdateSettings };
  /**
   * The plugins the enabled sources offer, merged by priority, with what is installed of each.
   * Read again on `plugin.sourcesChanged` and `plugin.installedChanged`.
   */
  "plugin.remoteList": { params: PluginRemoteListParams; result: PluginRemoteListResult };
  /** A listed version's logo, verified against the source's index; `null` when it has none or the source is off. */
  "plugin.remoteLogo": { params: PluginRemoteLogoParams; result: PluginAssetResult | null };
  /** The update offers of the installed plugins, each from its own source, and the withdrawn versions with nothing newer. */
  "plugin.updates": { params: PluginUpdatesParams; result: PluginUpdatesResult };
}

/** The one text field each refusal reason carries. */
const REFUSAL_FIELD: ReadonlyMap<string, "id" | "name" | "message" | "badge" | "fingerprint"> = new Map([
  ["unknown-source", "id"],
  ["built-in", "id"],
  ["duplicate", "id"],
  ["name-reserved", "name"],
  ["bad-name", "message"],
  ["bad-address", "message"],
  ["source-unreachable", "message"],
  ["not-a-repository", "message"],
  ["badge-needs-confirmation", "badge"],
  ["badge-not-allowed", "badge"],
  ["root-changed", "fingerprint"],
]);

/** A `-32002` refusal's SourceRefusal, when the error is one and reads as one. */
export function sourceRefusalOf(error: unknown): SourceRefusal | null {
  if (!(error instanceof RpcFailure) || error.code !== codes.conflict) return null;
  const data: unknown = error.data;
  if (!isRecord(data) || typeof data.reason !== "string") return null;
  const field = REFUSAL_FIELD.get(data.reason);
  if (field === undefined) return null;
  const value = text(data[field]);
  if (value === null) return null;
  return { reason: data.reason, [field]: value } as SourceRefusal;
}

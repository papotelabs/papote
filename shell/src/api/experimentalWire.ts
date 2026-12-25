// Settings › Experimental's methods and wire (wiki: Settings › Experimental): `experimental.get`
// and `experimental.set`, the `experimental.changed` notification (the whole flags object, to every
// connection, the sender included) and the `-32008` refusal of a method whose feature is off, its
// `data` a FeatureDisabledData. What comes off the wire is untrusted: anything else reads as `null`.

import type { ExperimentalFlag } from "@bindings/ExperimentalFlag";
import type { ExperimentalFlags } from "@bindings/ExperimentalFlags";
import type { ExperimentalGetParams } from "@bindings/ExperimentalGetParams";
import type { ExperimentalSetParams } from "@bindings/ExperimentalSetParams";
import { isRecord } from "./json";
import { RpcFailure, codes } from "./rpc";

/** The flags' methods, merged into `Methods`. Instance-wide. */
export interface ExperimentalMethods {
  /** Every flag as stored. */
  "experimental.get": { params: ExperimentalGetParams; result: ExperimentalFlags };
  /** Turns one flag on or off; answers every flag after the change, then `experimental.changed` follows. */
  "experimental.set": { params: ExperimentalSetParams; result: ExperimentalFlags };
}

/** Every flag, in the order Settings › Experimental lists them. */
export const EXPERIMENTAL_FLAGS: readonly ExperimentalFlag[] = ["remoteMarketplace", "updates", "experimentalPlugins", "mcpServers", "connectedAccounts", "remoteBackend"];

/** The newer flags: an older server leaves them out, which reads as off. */
const OPTIONAL_FLAGS = ["experimentalPlugins", "mcpServers", "connectedAccounts", "remoteBackend"] as const;

/**
 * The flags object, when it reads as one: each flag a boolean. `experimentalPlugins`,
 * `mcpServers`, `connectedAccounts` and `remoteBackend`, newer, may be absent (an older server), which reads as off
 * and is left out; any other type refuses the whole object.
 */
export function experimentalFlagsOf(value: unknown): ExperimentalFlags | null {
  if (!isRecord(value)) return null;
  const { remoteMarketplace, updates } = value;
  if (typeof remoteMarketplace !== "boolean" || typeof updates !== "boolean") return null;
  const flags: ExperimentalFlags = { remoteMarketplace, updates };
  for (const flag of OPTIONAL_FLAGS) {
    const on = value[flag];
    if (on === undefined) continue;
    if (typeof on !== "boolean") return null;
    flags[flag] = on;
  }
  return flags;
}

/** The flag a `-32008` refusal names, when the error is one and reads as one. */
export function featureDisabledOf(error: unknown): ExperimentalFlag | null {
  if (!(error instanceof RpcFailure) || error.code !== codes.featureDisabled) return null;
  const data: unknown = error.data;
  if (!isRecord(data)) return null;
  return EXPERIMENTAL_FLAGS.find((f) => f === data.flag) ?? null;
}

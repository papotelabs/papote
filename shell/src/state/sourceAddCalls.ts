// The calls of Add a source (wiki: Updates and distribution › Sources and the remote catalogue,
// step 13): `plugin.sourceProbe` reads a repository's root, `plugin.sourceAdd` saves the source.
// The form reads their outcomes; it never sees the socket. Nothing is written into the sources'
// list: the server's `plugin.sourcesChanged` brings the new row (pluginSources.ts).

import type { PluginSourceAddParams } from "@bindings/PluginSourceAddParams";
import type { PluginSourceProbeResult } from "@bindings/PluginSourceProbeResult";
import type { SourceView } from "@bindings/SourceView";
import { sourceRefusalOf } from "../api/sourcesWire";
import { connection, messageOf } from "./client";
import { type AddPlaced, type ProbeKey, placeAddRefusal, probeParams } from "./sourceAdd";
import { sx } from "./sourceStrings";

/** What reading a root came to: its reading (which may carry a problem), or why there is none. */
export type ProbeOutcome =
  | { kind: "read"; result: PluginSourceProbeResult }
  | { kind: "failed"; text: string };

/** Reads the root for `key`. A refusal (`bad-address`, `source-unreachable`, `not-a-repository`) is its message. */
export async function probeSource(key: ProbeKey): Promise<ProbeOutcome> {
  try {
    const result = await connection.request("plugin.sourceProbe", probeParams(key));
    return { kind: "read", result };
  } catch (error: unknown) {
    const refusal = sourceRefusalOf(error);
    const message = refusal !== null && "message" in refusal ? refusal.message : messageOf(error);
    return { kind: "failed", text: sx("add.fpFailed", { message }) };
  }
}

/** What Add came to: the new source, a refusal placed on the form, or another failure. */
export type AddOutcome =
  | { kind: "added"; view: SourceView }
  | { kind: "refused"; placed: AddPlaced }
  | { kind: "failed"; text: string };

/** Saves the source. `nameOf` names a saved source by its id, for a duplicate. */
export async function addSource(params: PluginSourceAddParams, nameOf: (id: string) => string): Promise<AddOutcome> {
  try {
    const view = await connection.request("plugin.sourceAdd", params);
    return { kind: "added", view };
  } catch (error: unknown) {
    const refusal = sourceRefusalOf(error);
    if (refusal === null) return { kind: "failed", text: sx("add.failed", { message: messageOf(error) }) };
    return { kind: "refused", placed: placeAddRefusal(refusal, params, nameOf) };
  }
}

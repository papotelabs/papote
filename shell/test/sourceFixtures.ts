// A SourceView for the sources tests: an ok company copy checked 4 minutes before NOW.

import type { SourceView } from "@bindings/SourceView";

export const NOW = new Date(2026, 10, 25, 12, 0).getTime();
export const MIN = 60_000;

export function source(id: string, over: Partial<SourceView> = {}): SourceView {
  return {
    id,
    kind: "company-copy",
    name: id,
    address: `https://${id}.example`,
    channel: "stable",
    enabled: true,
    builtIn: false,
    derived: false,
    badge: null,
    rootFingerprint: null,
    state: "ok",
    since: null,
    lastChecked: NOW - 4 * MIN,
    pluginCount: null,
    message: null,
    ...over,
  };
}


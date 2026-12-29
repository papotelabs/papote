// What a status feed's body draws alike: the open incidents, and the whole body of a tab's services
// section (the overall line, the services, the incidents). When it was read is the header's
// "Updated {time}". Only `ui-*` components; the words come from the plugin's strings.

import { el, type ElementNode } from "../view/index.js";
import { small } from "./draw.js";
import { httpsOnly, isoMs } from "./model.js";
import type { Incident, Service, StatusLike } from "./types.js";

/** The words the incidents need; a plugin's `Strings` has them all. */
export interface IncidentStrings {
  t(key: "incidents" | "incidentMeta", vars?: Record<string, string | number>): string;
  word(family: "inc", value: string): string;
  time(ms: number): string;
}

/** The open incidents under their heading; nothing when there is none. */
export function incidentItems(incidents: readonly Incident[], s: IncidentStrings): ElementNode[] {
  if (incidents.length === 0) return [];
  const items = incidents.map((i) => {
    const at = isoMs(i.updatedAt);
    const url = httpsOnly(i.url);
    return el("ui-stack", { gap: 1 }, [
      url ? el("ui-link", { href: url }, [i.name]) : el("ui-text", { emphasis: "high" }, [i.name]),
      small(s.t("incidentMeta", { status: s.word("inc", i.status), impact: i.impact || "–", time: at === null ? "–" : s.time(at) })),
      ...(i.latestUpdate ? [el("ui-text", { size: "small" }, [i.latestUpdate])] : []),
    ]);
  });
  return [el("ui-heading", { level: 4 }, [s.t("incidents")]), ...items];
}

/** What differs between plugins' status bodies. */
export interface StatusDetailOptions {
  /** The overall line. */
  overall: ElementNode;
  /** One service and its state. */
  service(x: Service): ElementNode;
}

/** The status body: overall line, services, incidents. */
export function statusDetail(st: StatusLike, s: IncidentStrings, o: StatusDetailOptions): ElementNode {
  return el("ui-stack", { gap: 3 }, [o.overall, el("ui-stack", { gap: 1 }, st.components.map((x) => o.service(x))), ...incidentItems(st.incidents, s)]);
}

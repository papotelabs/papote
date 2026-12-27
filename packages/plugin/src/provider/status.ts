// What a status feed's body draws alike: the open incidents, and the whole body of a tab's services
// section (the overall line, the services, the incidents, when the page was updated and how often
// it is asked). Only `ui-*` components; the words come from the plugin's strings.

import { el, type ElementNode } from "../view/index.js";
import { small } from "./draw.js";
import { httpsOnly, isoMs } from "./model.js";
import type { Incident, Service, StatusLike } from "./types.js";

type IncidentKey = "incidents" | "incidentMeta";

/** The words the incidents need; a plugin's `Strings` has them all. */
export interface IncidentStrings {
  t(key: IncidentKey, vars?: Record<string, string | number>): string;
  word(family: "inc", value: string): string;
  time(ms: number): string;
}

/** The words of the whole body; a plugin's `Strings` has them all. */
export interface StatusDetailStrings extends Omit<IncidentStrings, "t"> {
  t(key: IncidentKey | "statusFoot" | "footNoIncident", vars?: Record<string, string | number>): string;
  plural(key: "every", count: number): string;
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
  /** The interval the reads come again at, in minutes. */
  every: number;
}

/** The status body: overall line, services, incidents, and a foot with the page's time and the interval. */
export function statusDetail(st: StatusLike & { updatedAt: string | null }, s: StatusDetailStrings, o: StatusDetailOptions): ElementNode {
  const parts: ElementNode[] = [o.overall, el("ui-stack", { gap: 1 }, st.components.map((x) => o.service(x))), ...incidentItems(st.incidents, s)];
  const updated = isoMs(st.updatedAt);
  const asked = s.plural("every", o.every);
  const foot = updated === null ? asked : s.t("statusFoot", { time: s.time(updated), every: asked });
  parts.push(small(st.incidents.length === 0 ? s.t("footNoIncident", { foot }) : foot));
  return el("ui-stack", { gap: 3 }, parts);
}

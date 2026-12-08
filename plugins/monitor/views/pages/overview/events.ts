// The Overview's Events card (mockup monitor-plugin#overview, the card beside "Top by memory"):
// the alerts that started and cleared in the last day, newest first, each with its time (and its
// day when not today), an "alert" or "cleared" badge, the rule, and for a clearing how long it held.
//
// The mockup's other events (a peak, a session starting or ending) are left out: `alerts` answers
// only the alerts' starts and clearings. A rule is named with today's settings: an event from
// before a setting changed reads with the new bar.

import { el, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import { Holder, type Drawn } from "../../shared/live.ts";
import type { PageEnv } from "../../shared/page.ts";
import { eventRows } from "../alerts/model.ts";
import type { AlertWords } from "../alerts/strings.ts";
import { rule } from "../alerts/text.ts";
import type { OverviewWords } from "./strings.ts";

/** When an event was, from now: its time today, the weekday or the date before (an event of yesterday is not read as today's). */
const whenOf = (e: PageEnv, at: number): string => e.formats.when(at, e.now);

/** What the list shows, as a key: it is built again only when an event comes, a setting changes or a day turns. */
function keyOf(e: PageEnv): string {
  const alerts = e.state.alerts;
  return alerts ? JSON.stringify([alerts.events, alerts.settings, alerts.events.map((ev) => whenOf(e, ev.at))]) : "none";
}

function list(e: PageEnv, w: OverviewWords, aw: AlertWords): Drawn<PageEnv> {
  const f = e.formats;
  const alerts = e.state.alerts;
  const small = (text: string): ElementNode => el("ui-text", { size: "small", emphasis: "low" }, [text]);
  if (!alerts) return { node: small(e.state.errors.alerts ? w.t("eventsFailed") : ""), update: () => [] };
  const rows = eventRows(alerts.events);
  if (rows.length === 0) return { node: small(w.t("eventsNone")), update: () => [] };
  const node = el("ui-table", { label: w.t("eventsTable"), columns: [{ label: w.t("colTime") }, { label: w.t("colEvent") }] },
    rows.map((r) => {
      const started = r.state === "started";
      const what = rule(r.id, alerts.settings, started, f, aw);
      return el("ui-table-row", {}, [
        el("ui-text", { size: "small", emphasis: "low" }, [whenOf(e, r.at)]),
        el("ui-row", { gap: 2, align: "center", wrap: true }, [
          el("ui-badge", { tone: started ? "warning" : "success" }, [w.t(started ? "eventAlert" : "eventCleared")]),
          el("ui-text", { size: "small" }, [what]),
          ...(r.held !== null ? [small(aw.t("held", { duration: f.duration(r.held) }))] : []),
        ]),
      ]);
    }));
  return { node, update: () => [] };
}

export function eventsCard(w: OverviewWords, aw: AlertWords): Drawn<PageEnv> {
  const body = new Holder<PageEnv>();
  const node = el("ui-card", { title: w.t("events"), subtitle: w.t("eventsSpan"), level: 3 }, [body.node]);
  const update = (e: PageEnv): MutationRecord[] => body.show(keyOf(e) + (e.state.errors.alerts ? ":failed" : ""), (s) => list(s, w, aw), e);
  return { node, update };
}
